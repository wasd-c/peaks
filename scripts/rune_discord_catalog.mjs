// Run with Node 22+ to refresh the standalone Rune allowlists from Electron.
import {readFileSync,writeFileSync} from 'node:fs'
import {stripTypeScriptTypes} from 'node:module'
const tables=['agentLookup','championLookup','mapLookup','modeLookup','LEAGUE_QUEUE_MODES','TFT_QUEUE_MODES','leagueModeLookup','tftModeLookup','leagueMapLookup','LEAGUE_PHASES','VALORANT_PHASES']
const code=stripTypeScriptTypes(readFileSync(new URL('../electron/discordActivity.ts',import.meta.url),'utf8'))
const module=await import('data:text/javascript;base64,'+Buffer.from(code+'\nexport { '+tables.join(',')+', FIVE_PLAYER_PARTY_MODES, LEAGUE_DEFAULT_IMAGE }').toString('base64'))
const data=Object.fromEntries(tables.map(name=>[name,Object.fromEntries(module[name])]))
for(const key of ['DISCORD_PEAKS_IMAGE','DISCORD_TFT_IMAGE','LEAGUE_DEFAULT_IMAGE']) data[key]=module[key]
data.five=[...module.FIVE_PLAYER_PARTY_MODES]
writeFileSync(new URL('rune_discord.json',import.meta.url), JSON.stringify(data,null,2)+'\n')
