import {Alert, Result, Spin, Tag} from 'antd'
import {accountRegionLabel} from '../accountRegions'
import {accountConnectionError} from '../accountConnection'
import {t, useLocale, displayText} from '../i18n'
import {usePlayerPrivacy} from './PlayerPrivacy'
import {useCallback, useEffect, useRef, useState} from 'react'
import {Avatar, Button, Dialog, DialogHeader, HStack, Icon, Layout, LayoutContent, LayoutFooter, List, ListItem, Spinner, Text, VStack} from '../ui'
import {ArrowUpRight, ChevronRight, ExternalLink, Fingerprint, Gamepad2, KeyRound, QrCode, ShieldCheck} from 'lucide-react'
import type {Account, RiotMfaSetupResult} from '../types'
import {MFA_VERIFICATION_WARNING} from '../mfa'

type AddAccountSource = 'automatic' | 'browser' | 'local_client'

interface AddAccountDialogProps {
  isOpen: boolean
  onOpenChange: (isOpen: boolean) => void
  onConnect: (source: AddAccountSource) => Promise<'choose' | 'complete'>
  onCancel: () => Promise<void>
}

type AccountConnectionState = 'choose' | 'connecting' | 'error'

const userFacingError = (error: unknown, fallback: string) => (
  error instanceof Error
    ? error.message.replace(/^Error invoking remote method '[^']+': Error:\s*/, '')
    : fallback
)

export function AddAccountDialog({isOpen, onOpenChange, onConnect, onCancel}: AddAccountDialogProps) {
  useLocale()
  const {redact} = usePlayerPrivacy()
  const [connectionState, setConnectionState] = useState<AccountConnectionState>('connecting')
  const [errorMessage, setErrorMessage] = useState('')
  const attemptId = useRef(0)
  const started = useRef(false)
  const [source, setSource] = useState<AddAccountSource>('automatic')
  const [cancelling, setCancelling] = useState(false)

  const cancel = async () => {
    attemptId.current += 1
    setCancelling(true)
    try {
      await onCancel()
      onOpenChange(false)
    } catch {
      setErrorMessage(t('Could not cancel the connection. Try again.'))
      setConnectionState('error')
    } finally {
      setCancelling(false)
    }
  }

  const connect = useCallback(async (method: AddAccountSource) => {
    const currentAttempt = ++attemptId.current
    setSource(method)
    setConnectionState('connecting')
    setErrorMessage('')

    try {
      const outcome = await onConnect(method)
      if (currentAttempt !== attemptId.current) return
      if (outcome === 'choose') setConnectionState('choose')
      else onOpenChange(false)
    } catch (error) {
      if (currentAttempt !== attemptId.current) return
      setErrorMessage(userFacingError(error, 'Riot sign-in could not be completed'))
      setConnectionState('error')
    }
  }, [onConnect, onOpenChange])

  useEffect(() => {
    if (!isOpen) {
      started.current = false
      attemptId.current += 1
      setConnectionState('connecting')
      setSource('automatic')
      setErrorMessage('')
    } else if (!started.current) {
      started.current = true
      void connect('automatic')
    }
  }, [connect, isOpen])

  return (
    <Dialog
      className="pd-dialog pd-dialog--connection"
      isOpen={isOpen}
      onOpenChange={onOpenChange}
      purpose={connectionState === 'connecting' ? 'required' : 'info'}
      maxHeight="calc(100dvh - var(--spacing-8))"
      width="calc(var(--spacing-12) * 12)"
      padding={0}>
      <Layout
        height="auto"
        defaultHasDividers
        padding={6}
        header={
          <DialogHeader
            title={t("Add a Riot account")}
            startContent={<HStack className="pd-dialog__header-icon" align="center" justify="center"><Icon icon={Fingerprint} /></HStack>}
            onOpenChange={connectionState !== 'connecting' ? onOpenChange : undefined}
          />
        }
        content={
          <LayoutContent padding={6} isScrollable>
            {connectionState === 'choose' ? <VStack gap={3}>
              <Button label={t('Sign in with Riot in browser')} icon={<Icon icon={ExternalLink} />} variant="primary" width="100%"
                onClick={() => { void connect('browser') }} />
              <Text type="supporting" color="secondary">{t('Add another account without signing out of Riot Client.')}</Text>
              <Button label={t('Use the active Riot Client account')} icon={<Icon icon={Gamepad2} />} width="100%"
                onClick={() => { void connect('local_client') }} />
            </VStack> : <VStack gap={4}>
              <Result className="pd-dialog__result" status={connectionState === 'error' ? 'error' : undefined}
                icon={connectionState === 'connecting' ? <Spin size="large" aria-label={t("Connecting Riot account")} /> : undefined}
                title={<span role={connectionState === 'error' ? 'alert' : 'status'}>{connectionState === 'connecting' ? t("Connecting your account…") : t("Could not add the account")}</span>}
                subTitle={connectionState === 'error' ? redact(displayText(errorMessage))
                  : t(source === 'local_client' ? 'Checking the active Riot Client account…' : 'Complete sign-in in the Riot browser window.')} />
            </VStack>}
          </LayoutContent>
        }
        footer={connectionState === 'error' ? (
          <LayoutFooter hasDivider padding={6}>
            <HStack gap={2} justify="end">
              <Button label={t('Back')} variant="ghost" onClick={() => setConnectionState('choose')} />
              <Button label={t("Try again")} variant="primary" endContent={<Icon icon={ArrowUpRight} />} clickAction={() => connect(source)} />
            </HStack>
          </LayoutFooter>
        ) : connectionState === 'connecting' ? (
          <LayoutFooter hasDivider padding={6}>
            <HStack justify="end"><Button label={t('Cancel')} variant="ghost" isLoading={cancelling} onClick={() => { void cancel() }} /></HStack>
          </LayoutFooter>
        ) : undefined}
      />
    </Dialog>
  )
}

interface ConnectDialogProps {
  account: Account | null
  isOpen: boolean
  mfaOnly?: boolean
  onOpenChange: (isOpen: boolean) => void
  onConnectQr: (account: Account) => Promise<void>
  onCopyTotp: (account: Account) => Promise<void>
  onAction: (command: 'import_session', account: Account) => Promise<void>
  onCancel: () => Promise<void>
  onEnableMfa: (account: Account, useBrowser: boolean) => Promise<RiotMfaSetupResult>
}

export function ConnectDialog({
  account,
  isOpen,
  mfaOnly = false,
  onOpenChange,
  onConnectQr,
  onCopyTotp,
  onAction,
  onCancel,
  onEnableMfa,
}: ConnectDialogProps) {
  useLocale()
  const {displayName, redact} = usePlayerPrivacy()
  const [totpState, setTotpState] = useState<'choices' | 'connecting' | 'enabling' | 'browser' | 'partial'>('choices')
  const busyRef = useRef(false)
  const [totpError, setTotpError] = useState('')
  const [mfaStarted, setMfaStarted] = useState(false)
  const [mfaNextStep, setMfaNextStep] = useState<'browser' | 'sign_in' | 'email' | null>(null)
  const [connectionKind, setConnectionKind] = useState<'qr' | 'session' | null>(null)
  const connectionAttempt = useRef(0)
  const [cancelling, setCancelling] = useState(false)
  const canConnectQr = account?.canConnectQr ?? account?.connected ?? false
  const canSaveRiotSession = account?.canSaveRiotSession ?? Boolean(account?.owned)
  const canSetupMfa = account?.canSetupMfa ?? (Boolean(account?.connected) && !account?.hasTotp)
  const mfaMode = mfaOnly || mfaStarted
  const mfaStep = mfaNextStep ?? (canSetupMfa ? null : 'sign_in')

  const connectQr = useCallback(async () => {
    if (!account || busyRef.current) return
    busyRef.current = true
    setTotpError('')
    setTotpState('connecting')
    setConnectionKind('qr')
    const attempt = ++connectionAttempt.current
    try {
      await onConnectQr(account)
      if (attempt === connectionAttempt.current) onOpenChange(false)
    } catch (error) {
      if (attempt !== connectionAttempt.current) return
      setTotpError(accountConnectionError(error))
      setTotpState('choices')
      setConnectionKind(null)
    } finally {
      busyRef.current = false
    }
  }, [account, onConnectQr, onOpenChange])

  const cancelConnection = async () => {
    connectionAttempt.current += 1
    setCancelling(true)
    try {
      await onCancel()
      onOpenChange(false)
    } catch {
      setTotpError(t('Could not cancel the connection. Try again.'))
      setTotpState('choices')
    } finally {
      busyRef.current = false
      setCancelling(false)
    }
  }

  useEffect(() => {
    if (isOpen) return
    setTotpState('choices')
    setTotpError('')
    setMfaStarted(false)
    setMfaNextStep(null)
    setConnectionKind(null)
    setCancelling(false)
  }, [isOpen])

  const choose = async () => {
    if (!account || busyRef.current) return
    busyRef.current = true
    setTotpError('')
    setTotpState('connecting')
    setConnectionKind('session')
    const attempt = ++connectionAttempt.current
    try {
      await onAction('import_session', account)
      if (attempt === connectionAttempt.current) onOpenChange(false)
    } catch (error) {
      if (attempt !== connectionAttempt.current) return
      setTotpError(userFacingError(error, 'Riot connection could not be completed'))
      setTotpState('choices')
      setConnectionKind(null)
    } finally {
      busyRef.current = false
    }
  }

  const enableMfa = async (useBrowser: boolean) => {
    if (!account || busyRef.current) return
    busyRef.current = true
    setMfaStarted(true)
    setTotpError('')
    setTotpState(useBrowser ? 'browser' : 'enabling')
    try {
      let result = await onEnableMfa(account, useBrowser)
      if (!useBrowser && 'nextStep' in result && result.nextStep === 'browser') {
        setMfaNextStep('browser')
        setTotpState('browser')
        result = await onEnableMfa(account, true)
      }
      if ('nextStep' in result) {
        if (result.nextStep === 'cancelled') {
          setTotpError(t('The Riot window closed before setup finished. You can reopen it to continue.'))
        } else {
          setMfaNextStep(result.nextStep)
        }
        setTotpState('choices')
        return
      }
      if (result.warning || !result.verified) {
        setTotpState('partial')
        return
      }
      setTotpState('choices')
      onOpenChange(false)
    } catch (error) {
      setTotpError(userFacingError(error, t('MFA could not be enabled. Please try again.')))
      setTotpState('choices')
    } finally {
      busyRef.current = false
      setCancelling(false)
    }
  }

  const cancelMfaBrowser = async () => {
    setCancelling(true)
    try {
      await onCancel()
    } catch {
      setCancelling(false)
    }
  }

  const busy = totpState === 'connecting' || totpState === 'enabling' || totpState === 'browser'

  const closeDialog = (nextOpen: boolean) => {
    if (nextOpen) return
    if (busy) return
    onOpenChange(false)
  }

  return (
    <Dialog
      className="pd-dialog pd-dialog--connection"
      isOpen={isOpen && Boolean(account)}
      onOpenChange={closeDialog}
      purpose={busy ? 'required' : 'form'}
      maxHeight="calc(100dvh - var(--spacing-8))"
      width="calc(var(--spacing-12) * 12)"
      padding={0}>
      <Layout
        height="auto"
        defaultHasDividers
        padding={6}
        header={
          <DialogHeader
            startContent={<HStack className="pd-dialog__header-icon" align="center" justify="center"><Icon icon={mfaMode ? ShieldCheck : Fingerprint} /></HStack>}
            title={mfaMode
              ? t('Set up Riot MFA')
              : busy
                ? t("Connecting Riot account…")
              : canConnectQr
                  ? t("Connect your account")
                  : t("Reconnect your account")}
            subtitle={mfaMode
              ? undefined
              : canConnectQr
                ? t("Choose how to connect this account to Riot Client.")
                : t("Sign in to Riot to enable QR connection for this account.")}
            onOpenChange={busy ? undefined : closeDialog}
          />
        }
        content={
          <LayoutContent padding={6} isScrollable>
            <VStack gap={5}>
              {account && (
                <HStack className="pd-dialog__identity" gap={4} align="center" justify="between" padding={4}>
                  <HStack gap={3} align="center">
                    <Avatar name={displayName(account.riotId)} src={account.avatar} size="lg" tooltip={false} />
                    <Text type="large" weight="semibold">{displayName(account.riotId)}</Text>
                  </HStack>
                  <Tag>{accountRegionLabel(account)}</Tag>
                </HStack>
              )}

              {busy ? (
                <VStack className="pd-dialog__progress" gap={5} width="100%" paddingBlock={4}>
                  <HStack gap={4} align="start">
                    <HStack className="pd-dialog__progress-icon" align="center" justify="center">
                    <Spinner
                      size="md"
                      aria-label={mfaMode ? t('MFA setup in progress') : t("Connecting Riot account")}
                    />
                    </HStack>
                    <VStack gap={1}>
                      <Text type="large" weight="semibold">
                        {totpState === 'browser'
                          ? t('Verifying your Riot account for MFA…')
                          : totpState === 'enabling'
                          ? t('Enabling MFA…')
                          : connectionKind === 'session'
                            ? t("Waiting for Riot sign-in…")
                            : t("Opening Riot Client and connecting…")}
                      </Text>
                      <Text color="secondary" role="status">
                        {totpState === 'browser'
                          ? t('Peaks opens the Riot Account website. If Riot asks you to sign in, use the account shown above. If email MFA is off, enable it and follow the link from Riot. Leave the window open so Peaks can finish setup.')
                          : totpState === 'enabling'
                          ? t('Peaks is checking your saved sign-in and setting up your authenticator.')
                          : connectionKind === 'session'
                            ? t("Finish signing in through the Riot window opened by Peaks. Use the selected account shown above.")
                            : t("Peaks opens Riot Client and connects the account shown above automatically.")}
                      </Text>
                      {totpState === 'browser' && mfaStep === 'browser' && (
                        <Text color="secondary">
                          {t('If Riot shows an access error and you use a VPN, turn it off and try again.')}
                        </Text>
                      )}
                    </VStack>
                  </HStack>
                  {totpState === 'connecting' && connectionKind === 'session' && account?.hasTotp ? (
                    <VStack gap={1}>
                      <Button
                        label={t("Copy authenticator code")}
                        variant="secondary"
                        icon={<Icon icon={KeyRound} />}
                        isInterruptible
                        clickAction={() => onCopyTotp(account)}
                      />
                      <Text type="supporting" color="secondary">{t("Paste it in the Riot sign-in window. The clipboard clears automatically.")}</Text>
                    </VStack>
                  ) : null}
                </VStack>
              ) : totpState === 'partial' ? (
                <Alert type="warning" showIcon role="alert" title={t("Saved, but Riot verification needs attention")} description={t(MFA_VERIFICATION_WARNING)} />
              ) : (
                <>
                  {totpError && (
                    <Alert type="error" showIcon role="alert" title={redact(displayText(totpError))} />
                  )}

                  {mfaMode ? mfaStep !== 'browser' && (
                    <Text color="secondary">
                      {mfaStep === 'email'
                        ? t('Turn on Email MFA in your Riot account. Follow the link Riot sends you, then Peaks will finish automatically.')
                        : mfaStep === 'sign_in'
                          ? t('Complete any sign-in or verification Riot asks for. Peaks will continue automatically.')
                          : t('Enable an authenticator for this Riot account so you can copy sign-in codes in Peaks.')}
                    </Text>
                  ) : (
                    <>
                      <List className="pd-dialog__actions" density="spacious" hasDividers>
                        {canConnectQr ? (
                          <ListItem
                            label={t("Connect to Riot Client")}
                            description={<Text color="secondary">{t("Open Riot Client and connect this account automatically.")}</Text>}
                            startContent={<Icon icon={QrCode} color="primary" />}
                            endContent={<Icon icon={ChevronRight} size="sm" color="secondary" />}
                            onClick={() => void connectQr()}
                          />
                        ) : null}
                        {canSaveRiotSession ? (
                          <ListItem
                            label={canConnectQr ? t("Refresh Riot sign-in") : t("Sign in to Riot again")}
                            description={<Text color="secondary">{t("Save a fresh connection for this account.")}</Text>}
                            startContent={<Icon icon={ShieldCheck} color="primary" />}
                            endContent={<Icon icon={ChevronRight} size="sm" color="secondary" />}
                            onClick={() => void choose()}
                          />
                        ) : null}
                        {canSaveRiotSession && !account?.hasTotp ? (
                          <ListItem
                            label={t('Set up Riot MFA')}
                            description={<Text color="secondary">{t('Use Peaks to generate sign-in codes for this account.')}</Text>}
                            startContent={<Icon icon={KeyRound} color="primary" />}
                            endContent={<Icon icon={ChevronRight} size="sm" color="secondary" />}
                            onClick={() => setMfaStarted(true)}
                          />
                        ) : null}
                      </List>
                      {account?.hasTotp ? (
                        <HStack gap={2} align="center">
                          <Icon icon={ShieldCheck} color="secondary" />
                          <Text type="supporting" color="secondary">{t("Authenticator ready. Copy a code from the account actions menu.")}</Text>
                        </HStack>
                      ) : null}
                    </>
                  )}
                </>
              )}
            </VStack>
          </LayoutContent>
        }
        footer={totpState === 'browser' ? (
          <LayoutFooter hasDivider padding={6}>
            <HStack justify="end"><Button label={t('Cancel')} variant="ghost" isLoading={cancelling} onClick={() => void cancelMfaBrowser()} /></HStack>
          </LayoutFooter>
        ) : totpState === 'connecting' ? (
          <LayoutFooter hasDivider padding={6}>
            <HStack justify="end"><Button label={t('Cancel')} variant="ghost" isLoading={cancelling} onClick={() => { void cancelConnection() }} /></HStack>
          </LayoutFooter>
        ) : totpState === 'partial' ? (
          <LayoutFooter hasDivider padding={6}>
            <HStack justify="end">
              <Button label={t("Done")} variant="primary" onClick={() => onOpenChange(false)} />
            </HStack>
          </LayoutFooter>
        ) : mfaMode && !busy ? (
          <LayoutFooter hasDivider padding={6}>
            <HStack justify="end" gap={2}>
              <Button label={t('Cancel')} variant="ghost" onClick={() => onOpenChange(false)} />
              <Button label={t(mfaStep ? 'Continue on Riot' : 'Enable MFA')} variant="primary"
                onClick={() => void enableMfa(Boolean(mfaStep))} />
            </HStack>
          </LayoutFooter>
        ) : undefined}
      />
    </Dialog>
  )
}
