import {Avatar, AvatarStatusDot, Text} from '../ui'

export function RiotAccountBadge({identity, image, status, isOnline, isCompact}: {
  identity: string
  image?: string
  status: string
  isOnline: boolean
  isCompact?: boolean
}) {
  return <>
    <Avatar size="sm" shape="rounded" name={identity} src={image} tooltip={false}
      status={<AvatarStatusDot variant={isOnline ? 'success' : 'neutral'} label={status} />} />
    {!isCompact && <span className="pd-sidebar-account__text">
      <Text type="supporting" size="2xs" color="secondary" maxLines={1}>{status}</Text>
      <Text weight="bold" maxLines={1}>{identity}</Text>
    </span>}
  </>
}
