import {ShieldCheck} from 'lucide-react'
import {Icon, Tooltip} from '../ui'

const RIOT_MOBILE_LABEL = 'Riot Mobile'

export function RiotAccountName({name, hasTotp, truncate = true}: {name: string; hasTotp?: boolean; truncate?: boolean}) {
  return <span className="pd-riot-account-name" data-truncate={truncate || undefined}>
    <span className="pd-riot-account-name__label">{name}</span>
    {hasTotp && <Tooltip content={RIOT_MOBILE_LABEL}>
      <span className="pd-riot-mobile-indicator" role="img" aria-label={RIOT_MOBILE_LABEL}>
        <Icon icon={ShieldCheck} />
      </span>
    </Tooltip>}
  </span>
}
