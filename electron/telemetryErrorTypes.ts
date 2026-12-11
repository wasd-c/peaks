/**
 * Failure types `command.completed` may report: reviewed exception class names
 * from the Python backend (`diagnostic_policy.ERROR_TYPES`) and Electron's own
 * failures. Names only; messages, stacks and payloads never leave the device.
 * Keep in step with the backend list and the diagnostics relay.
 */
export const BACKEND_ERROR_TYPES = [
  'AccountBindingError',
  'AccountIdentityMismatchError',
  'AccountOnboardingCancelledError',
  'AccountOnboardingError',
  'AccountOnboardingUnavailableError',
  'ApprovalRequired',
  'AssertionError',
  'AttributeError',
  'BrokenPipeError',
  'CancelledError',
  'ConnectTimeout',
  'ConnectionError',
  'ConnectionResetError',
  'CredentialsUnavailable',
  'Exception',
  'FileNotFoundError',
  'HTTPError',
  'IndexError',
  'InvalidPinError',
  'LocalQRClientRestarted',
  'LocalQRSessionReplaced',
  'InvalidToken',
  'JSONDecodeError',
  'KeyError',
  'LockfileError',
  'MissingPayload',
  'OSError',
  'OperationInProgress',
  'PermissionError',
  'ProxyError',
  'QRParseError',
  'ReadTimeout',
  'RequestException',
  'RiotAccountSessionChallengeError',
  'RiotAccountSessionError',
  'RiotAccountSessionHttpError',
  'RiotApiError',
  'RiotApiTransportError',
  'RiotBrowserLoginError',
  'RiotBrowserUnavailableError',
  'RiotClientError',
  'RiotClientUnavailable',
  'RiotConnectError',
  'RiotConnectHTTPError',
  'RiotConnectTransportError',
  'RiotMfaError',
  'RiotMfaHttpError',
  'RiotMobileTotpBrowserRequiredError',
  'RiotMobileTotpConfirmationError',
  'RiotMobileTotpIdentityMismatchError',
  'RiotMobileTotpPersistenceError',
  'RiotMobileTotpPrerequisiteError',
  'RiotMobileTotpSetupCancelledError',
  'RiotMobileTotpSetupError',
  'RiotMobileTotpSignInRequiredError',
  'RiotSessionImportError',
  'RuntimeError',
  'SSLError',
  'SeedParseError',
  'SessionAuthorizationError',
  'SessionAuthorizationHTTPError',
  'SessionDetailsRequired',
  'SessionExpired',
  'SessionReauthenticationRequired',
  'SessionSettingsError',
  'Timeout',
  'TimeoutError',
  'TypeError',
  'UnicodeDecodeError',
  'UnicodeEncodeError',
  'UnsupportedPlatformError',
  'UnsupportedRiotRegion',
  'UnsupportedValorantApiError',
  'ValorantMetadataError',
  'ValueError',
  'VaultAlreadyInitializedError',
  'VaultBackoffError',
  'VaultCorruptedError',
  'VaultError',
  'VaultKeyUnavailableError',
  'VaultLockedError',
  'VaultNotInitializedError',
  '_SessionIdentityMismatchError',
  '_SessionImportBindingError',
] as const

export const ELECTRON_ERROR_TYPES = [
  // The renderer asked for a command Electron does not forward.
  'UnsupportedRequest',
  // The Python service could not start, or stopped while a command ran.
  'BackendUnavailable',
  'BackendStopped',
  // Any other failure in Electron (QR image, clipboard, updater...).
  'Unclassified',
] as const

export const ERROR_TYPES: ReadonlySet<string> = new Set([...BACKEND_ERROR_TYPES, ...ELECTRON_ERROR_TYPES])

/** Error carrying a reviewed failure type for diagnostics. */
export function typedError(message: string, errorType: string): Error & {errorType: string} {
  return Object.assign(new Error(message), {errorType})
}

/** The reviewed failure type an error carries, or `Unclassified`. */
export function errorTypeOf(error: unknown): string {
  const type = error && typeof error === 'object' && 'errorType' in error ? (error as {errorType: unknown}).errorType : undefined
  return typeof type === 'string' && ERROR_TYPES.has(type) ? type : 'Unclassified'
}
