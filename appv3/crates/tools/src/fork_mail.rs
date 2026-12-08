//! Fork: a small IMAP client (TLS, LOGIN, EXAMINE, UID SEARCH / FETCH,
//! APPEND) for the assistant's email tools. Read-only on the inbox: messages
//! are fetched with `BODY.PEEK` so nothing is marked read; the only write is
//! a draft appended to the Drafts folder. Nothing is ever sent.

use appv3_core::fork_assistant::AssistantConfig;
use mail_parser::{MessageParser, MimeHeaders};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

const TIMEOUT: Duration = Duration::from_secs(30);

pub struct Imap {
    s: BufReader<TlsStream<TcpStream>>,
    tag: u32,
}

/// One server response: untagged lines (with any literals inlined as raw
/// bytes after their line) and the final tagged status line.
pub struct Reply {
    pub items: Vec<(String, Vec<u8>)>,
    pub status: String,
}

fn tls_config() -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    for c in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(c);
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().expect("tls versions").with_root_certificates(roots).with_no_client_auth();
    Arc::new(cfg)
}

pub fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Imap {
    pub async fn connect(cfg: &AssistantConfig) -> Result<Self, String> {
        let host = if cfg.imap_host.trim().is_empty() { AssistantConfig::guess_host(&cfg.imap_user).unwrap_or("").to_string() } else { cfg.imap_host.trim().to_string() };
        if host.is_empty() {
            return Err("No IMAP server set".into());
        }
        let port = if cfg.imap_port == 0 { 993 } else { cfg.imap_port };
        let tcp = tokio::time::timeout(TIMEOUT, TcpStream::connect((host.as_str(), port))).await.map_err(|_| format!("{host}:{port} timed out"))?.map_err(|e| format!("Connect {host}:{port}: {e}"))?;
        let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(|e| e.to_string())?;
        let tls = tokio_rustls::TlsConnector::from(tls_config()).connect(name, tcp).await.map_err(|e| format!("TLS {host}: {e}"))?;
        let mut me = Imap { s: BufReader::new(tls), tag: 0 };
        let mut greet = String::new();
        me.read_line(&mut greet).await?;
        let r = me.cmd(&format!("LOGIN {} {}", quote(cfg.imap_user.trim()), quote(&cfg.imap_password))).await?;
        if !r.ok() {
            return Err(format!("Sign-in refused: {} (use an app password; Gmail and Outlook need IMAP turned on)", r.status));
        }
        Ok(me)
    }

    async fn read_line(&mut self, out: &mut String) -> Result<(), String> {
        out.clear();
        let n = tokio::time::timeout(TIMEOUT, self.s.read_line(out)).await.map_err(|_| "IMAP timed out".to_string())?.map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("IMAP connection closed".into());
        }
        Ok(())
    }

    /// A trailing `{n}` literal marker's size.
    fn literal(line: &str) -> Option<usize> {
        let t = line.trim_end();
        let open = t.rfind('{')?;
        t.ends_with('}').then(|| t[open + 1..t.len() - 1].trim_end_matches('+').parse().ok()).flatten()
    }

    async fn read_reply(&mut self, tag: &str) -> Result<Reply, String> {
        let mut items = Vec::new();
        loop {
            let mut line = String::new();
            self.read_line(&mut line).await?;
            if line.starts_with(tag) && line[tag.len()..].starts_with(' ') {
                return Ok(Reply { items, status: line[tag.len() + 1..].trim().to_string() });
            }
            let mut head = line.clone();
            let mut data = Vec::new();
            while let Some(n) = Self::literal(&head) {
                let mut buf = vec![0u8; n];
                tokio::time::timeout(TIMEOUT, self.s.read_exact(&mut buf)).await.map_err(|_| "IMAP timed out".to_string())?.map_err(|e| e.to_string())?;
                data.extend_from_slice(&buf);
                let mut rest = String::new();
                self.read_line(&mut rest).await?;
                head = rest.clone();
                line.push_str(&rest);
            }
            items.push((line, data));
        }
    }

    pub async fn cmd(&mut self, c: &str) -> Result<Reply, String> {
        self.tag += 1;
        let tag = format!("A{:04}", self.tag);
        self.s.get_mut().write_all(format!("{tag} {c}\r\n").as_bytes()).await.map_err(|e| e.to_string())?;
        self.read_reply(&tag).await
    }

    /// `APPEND` with a literal (waits for the server's `+` go-ahead).
    pub async fn append(&mut self, mailbox: &str, flags: &str, msg: &[u8]) -> Result<Reply, String> {
        self.tag += 1;
        let tag = format!("A{:04}", self.tag);
        self.s.get_mut().write_all(format!("{tag} APPEND {} ({flags}) {{{}}}\r\n", quote(mailbox), msg.len()).as_bytes()).await.map_err(|e| e.to_string())?;
        let mut line = String::new();
        self.read_line(&mut line).await?;
        if !line.starts_with('+') {
            return Err(format!("Drafts refused: {}", line.trim()));
        }
        self.s.get_mut().write_all(msg).await.map_err(|e| e.to_string())?;
        self.s.get_mut().write_all(b"\r\n").await.map_err(|e| e.to_string())?;
        self.read_reply(&tag).await
    }

    pub async fn logout(mut self) {
        let _ = self.cmd("LOGOUT").await;
    }
}

impl Reply {
    pub fn ok(&self) -> bool {
        self.status.starts_with("OK")
    }
}

pub struct Summary {
    pub uid: u32,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub unread: bool,
}

fn addr(m: &mail_parser::Message) -> String {
    m.from()
        .and_then(|a| a.first())
        .map(|a| match (a.name(), a.address()) {
            (Some(n), Some(e)) => format!("{n} <{e}>"),
            (None, Some(e)) => e.to_string(),
            (Some(n), None) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default()
}

fn uid_of(line: &str) -> Option<u32> {
    let i = line.find("UID ")?;
    line[i + 4..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// Newest messages of `folder` (unread only, or matching `query`), newest first.
pub async fn list(cfg: &AssistantConfig, folder: &str, unread_only: bool, query: Option<&str>, limit: usize) -> Result<Vec<Summary>, String> {
    let mut c = Imap::connect(cfg).await?;
    let r = c.cmd(&format!("EXAMINE {}", quote(folder))).await?;
    if !r.ok() {
        return Err(format!("No folder {folder}: {}", r.status));
    }
    let mut crit = String::from(if unread_only { "UNSEEN" } else { "ALL" });
    if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
        crit = format!("{crit} TEXT {}", quote(q));
    }
    let r = c.cmd(&format!("UID SEARCH CHARSET UTF-8 {crit}")).await?;
    let r = if r.ok() { r } else { c.cmd(&format!("UID SEARCH {crit}")).await? };
    let mut uids: Vec<u32> = r.items.iter().filter(|(l, _)| l.starts_with("* SEARCH")).flat_map(|(l, _)| l[8..].split_whitespace().filter_map(|x| x.parse().ok()).collect::<Vec<u32>>()).collect();
    uids.sort_unstable();
    let pick: Vec<String> = uids.iter().rev().take(limit.clamp(1, 50)).map(|u| u.to_string()).collect();
    let mut out = Vec::new();
    if !pick.is_empty() {
        let r = c.cmd(&format!("UID FETCH {} (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])", pick.join(","))).await?;
        for (line, data) in &r.items {
            let Some(uid) = uid_of(line) else { continue };
            let Some(m) = MessageParser::default().parse(data) else { continue };
            out.push(Summary {
                uid,
                from: addr(&m),
                subject: m.subject().unwrap_or("(no subject)").to_string(),
                date: m.date().map(|d| d.to_rfc3339()).unwrap_or_default(),
                unread: !line.contains("\\Seen"),
            });
        }
        out.sort_by(|a, b| b.uid.cmp(&a.uid));
    }
    c.logout().await;
    Ok(out)
}

/// One message as text: headers, body (text part, or HTML stripped), attachments listed.
pub async fn read(cfg: &AssistantConfig, folder: &str, uid: u32, max_chars: usize) -> Result<String, String> {
    let mut c = Imap::connect(cfg).await?;
    let r = c.cmd(&format!("EXAMINE {}", quote(folder))).await?;
    if !r.ok() {
        return Err(format!("No folder {folder}: {}", r.status));
    }
    let r = c.cmd(&format!("UID FETCH {uid} (UID BODY.PEEK[])")).await?;
    c.logout().await;
    let data = r.items.iter().find(|(l, d)| uid_of(l) == Some(uid) && !d.is_empty()).map(|(_, d)| d.clone()).ok_or_else(|| format!("No message with uid {uid}"))?;
    let m = MessageParser::default().parse(&data).ok_or("Could not read the message")?;
    let to = m.to().map(|a| a.iter().filter_map(|x| x.address()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    let mut body = m.body_text(0).map(|b| b.to_string()).unwrap_or_default();
    if body.trim().is_empty() {
        body = m.body_html(0).map(|h| strip_html(&h)).unwrap_or_default();
    }
    let body: String = body.chars().take(max_chars).collect();
    let atts: Vec<String> = m.attachments().filter_map(|a| a.attachment_name().map(String::from)).collect();
    let mut out = format!(
        "uid: {uid}\nfrom: {}\nto: {to}\nsubject: {}\ndate: {}\nmessage-id: {}\n",
        addr(&m),
        m.subject().unwrap_or(""),
        m.date().map(|d| d.to_rfc3339()).unwrap_or_default(),
        m.message_id().unwrap_or("")
    );
    if !atts.is_empty() {
        out.push_str(&format!("attachments: {}\n", atts.join(", ")));
    }
    out.push_str("\n");
    out.push_str(body.trim());
    Ok(out)
}

fn strip_html(h: &str) -> String {
    let no_tags = regex::Regex::new(r"(?s)<(script|style)[^>]*>.*?</(script|style)>|<[^>]+>").unwrap().replace_all(h, " ");
    no_tags.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn encode_header(s: &str) -> String {
    use base64::Engine;
    if s.is_ascii() {
        s.to_string()
    } else {
        format!("=?UTF-8?B?{}?=", base64::engine::general_purpose::STANDARD.encode(s))
    }
}

/// Save a draft (never sends). Returns the Drafts folder it went to.
pub async fn draft(cfg: &AssistantConfig, to: &str, cc: Option<&str>, subject: &str, body: &str, in_reply_to: Option<&str>) -> Result<String, String> {
    use base64::Engine;
    let mut c = Imap::connect(cfg).await?;
    let r = c.cmd("LIST \"\" \"*\"").await?;
    let mut drafts = None;
    for (line, _) in &r.items {
        if line.contains("\\Drafts") {
            if let Some(name) = line.trim_end().rsplit_once(' ').map(|(_, n)| n.trim_matches('"').to_string()) {
                drafts = Some(name);
                break;
            }
        }
    }
    let drafts = drafts.unwrap_or_else(|| if r.items.iter().any(|(l, _)| l.contains("[Gmail]/Drafts")) { "[Gmail]/Drafts".into() } else { "Drafts".into() });
    let date = chrono::Utc::now().to_rfc2822();
    let mut msg = format!("Date: {date}\r\nFrom: {}\r\nTo: {to}\r\n", cfg.imap_user.trim());
    if let Some(cc) = cc.filter(|s| !s.trim().is_empty()) {
        msg.push_str(&format!("Cc: {cc}\r\n"));
    }
    if let Some(id) = in_reply_to.filter(|s| !s.trim().is_empty()) {
        let id = if id.starts_with('<') { id.to_string() } else { format!("<{id}>") };
        msg.push_str(&format!("In-Reply-To: {id}\r\nReferences: {id}\r\n"));
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(body.replace("\r\n", "\n").replace('\n', "\r\n"));
    let wrapped: Vec<&str> = b64.as_bytes().chunks(76).map(|ch| std::str::from_utf8(ch).unwrap_or("")).collect();
    msg.push_str(&format!(
        "Subject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
        encode_header(subject),
        wrapped.join("\r\n")
    ));
    let r = c.append(&drafts, "\\Draft \\Seen", msg.as_bytes()).await?;
    c.logout().await;
    if !r.ok() {
        return Err(format!("Could not save the draft: {}", r.status));
    }
    Ok(drafts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_and_uid() {
        assert_eq!(Imap::literal("* 12 FETCH (UID 7 BODY[] {342}\r\n"), Some(342));
        assert_eq!(Imap::literal("A0001 OK done\r\n"), None);
        assert_eq!(uid_of("* 3 FETCH (UID 1234 FLAGS (\\Seen)"), Some(1234));
        assert_eq!(quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }
}
