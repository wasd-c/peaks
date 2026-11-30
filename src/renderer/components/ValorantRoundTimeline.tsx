// Original Riot HUD textures from the CommunityDragon VALORANT 13.10 client archive.
import spike from '../assets/valorant-timeline/tx_icon_bomb_v2.png'
import kill from '../assets/valorant-timeline/tx_icon_kill.png'
import headshot from '../assets/valorant-timeline/tx_kilfeed_headshot.png'
import switchSides from '../assets/valorant-timeline/tx_ui_replay_switchsides.png'
import {formatNumber, t} from '../i18n'
import type {ValorantRound, ValorantRoundEvent} from '../types'
import {Tooltip, VisuallyHidden} from '../ui'

const events = {
  kill: {image: kill, label: 'Kill'},
  headshot: {image: headshot, label: 'Headshot'},
  plant: {image: spike, label: 'Spike planted'},
  defuse: {image: spike, label: 'Spike defused'},
} as const

const halfRounds = new Map([['competitive', 12], ['unrated', 12], ['premier', 12], ['swiftplay', 4], ['spikerush', 3]])

function EventIcon({event}: {event: ValorantRoundEvent}) {
  return <Tooltip content={t(events[event].label)} placement="above">
    <span className="round-timeline__event" data-event={event}><img src={events[event].image} alt="" /></span>
  </Tooltip>
}

export function ValorantRoundTimeline({rounds, mode, pending}: {rounds?: ValorantRound[]; mode?: string; pending?: boolean}) {
  if (!rounds?.length) return <p className="round-timeline round-timeline--empty">
    {t(pending ? 'Synchronizing match details…' : 'Round timeline unavailable')}
  </p>

  const queue = mode?.toLowerCase().replace(/\s+/g, '') ?? ''
  const half = halfRounds.get(queue)
  const alternatingOvertime = queue === 'competitive' || queue === 'premier'
  return <section className="round-timeline" aria-label={t('Round timeline')}>
    <div className="round-timeline__scroll" tabIndex={0} aria-label={t('Round timeline')}>
      <ol className="round-timeline__track" role="list">
        {rounds.map((round, index) => {
          const number = formatNumber(index + 1)
          const result = round.won === true ? 'win' : round.won === false ? 'loss' : 'unknown'
          const outcome = t(round.won === true ? 'Win' : round.won === false ? 'Loss' : 'Result unavailable')
          const switchLabel = half == null ? undefined : index === half ? t('Sides switched')
            : index === half * 2 ? t('Overtime begins')
            : index > half * 2 && alternatingOvertime ? t('Sides switched in overtime') : undefined
          const roundLabel = `${t('Round {{number}}', {number})} · ${outcome}`
          const description = [switchLabel, roundLabel, ...round.events.map(event => t(events[event].label))].filter(Boolean).join(' · ')
          return <li key={index} className="round-timeline__round" data-round={index + 1}>
            <VisuallyHidden>{description}</VisuallyHidden>
            {switchLabel && <Tooltip content={switchLabel} placement="above">
              <span className="round-timeline__switch" data-switch-before={index + 1} aria-hidden="true"><img src={switchSides} alt="" /></span>
            </Tooltip>}
            {round.events.length > 0 && <span className="round-timeline__branch" aria-hidden="true">
              {round.events.map((event, eventIndex) => <EventIcon key={eventIndex} event={event} />)}
            </span>}
            <Tooltip content={roundLabel} placement="above">
              <span className="round-timeline__dot" data-result={result} aria-hidden="true" />
            </Tooltip>
            <span className="round-timeline__number" aria-hidden="true">{number}</span>
          </li>
        })}
      </ol>
    </div>
  </section>
}
