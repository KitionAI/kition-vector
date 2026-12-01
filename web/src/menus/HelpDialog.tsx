import { Button, Dialog, useKitEditor } from '@kition/sdk/editor'

export type HelpTopic = 'about'

/**
 * Help › About: the editor's name and version. The keyboard shortcuts are the editor frame's list
 * (More › Keyboard Shortcuts…), with the tools' keys and Kition's own rows added by App.
 */
export function HelpDialog({ topic, version, onClose }: { topic: HelpTopic; version: string; onClose: () => void }) {
  const { t, testId } = useKitEditor()
  const close = (
    <Button variant="primary" onClick={onClose} data-testid={`${testId}-help-close`}>
      {t('close')}
    </Button>
  )
  return (
    <Dialog title={t('help.about')} actions={close} onClose={onClose} testId={`${testId}-${topic}`}>
      <p>
        <strong>Kition Vector</strong>
      </p>
      <p>{t('help.version', { version })}</p>
    </Dialog>
  )
}
