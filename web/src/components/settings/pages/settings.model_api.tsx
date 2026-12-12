/**
 * Settings -> Model API (fork): this PC's role (Main / Online access) and the URL + key to use its model
 * from any OpenAI-compatible app. On the phone: the PC's API URL and key only.
 */
import { ForkComputerSection } from '@/components/settings/ForkComputerSection'
import { HelperModelSection } from '@/components/settings/HelperModelSection'
import { SettingsPage } from '@/components/settings/SettingsPage'

export function ModelApiSettingsPage() {
  return (
    <SettingsPage title="Model API" description="Use the model running on your PC from any app that takes an OpenAI base URL and API key.">
      <ForkComputerSection />
      <HelperModelSection />
    </SettingsPage>
  )
}
