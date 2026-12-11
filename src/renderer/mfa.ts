/** Only known user-facing messages leave the MFA boundary; never show Riot responses. */
export function riotMfaError(error: unknown): string {
  const message = error instanceof Error ? error.message : ''
  if (/Riot refused account verification for MFA setup/i.test(message)) {
    return 'Riot refused to verify this account. If you use a VPN, turn it off and try again.'
  }
  if (/Riot rejected authenticator enrollment|Riot account state may have changed|Riot issued an authenticator secret, but Peaks could not encrypt it/i.test(message)) {
    return 'Peaks could not finish activating the authenticator. Check the MFA status on your Riot account before trying again.'
  }
  if (/Riot blocked the account connection/i.test(message)) {
    return 'Riot blocked the account connection. Please try again later.'
  }
  if (/Riot could not complete the account connection|HTTP (401|403)/i.test(message)) {
    return 'Riot could not complete the account connection. Please try again.'
  }
  if (/does not match the selected account/i.test(message)) {
    return 'The Riot window was signed in to a different account. Continue with the account shown above.'
  }
  if (/Enable email (multi-factor authentication in Riot account security|MFA in your Riot account first)/i.test(message)) {
    return 'Enable email MFA in your Riot account first, then try again.'
  }
  if (/authenticator.*already.*saved/i.test(message)) {
    return 'An authenticator is already saved for this account. Copy its code from the account actions menu.'
  }
  if (/already.*(enabled|authenticator|factor)|existing.*(authenticator|factor)|MFA_ALREADY_ENABLED/i.test(message)) {
    return 'An authenticator is already enabled on this Riot account. Peaks will not replace it.'
  }
  return 'MFA could not be enabled. Please try again.'
}

export const MFA_VERIFICATION_WARNING = 'Authenticator saved, but Riot could not confirm activation. Keep this account in Peaks so you can still copy its codes.'
