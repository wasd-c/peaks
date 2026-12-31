// Freeze only the incumbent synthetic account[0] VALORANT fixture. The roster
// verdict can differ from the match summary; both are deliberately preserved.
import { readFileSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { runInNewContext } from 'node:vm';
const source = readFileSync(new URL('../../../src/renderer/bridge.ts', import.meta.url), 'utf8');
const start = source.indexOf('const valorantMatchTeams:');
const end = source.indexOf('const followed: Player[]');
if (start < 0 || end <= start) throw Error('Electron fixture boundaries changed');
const make = stripTypeScriptTypes(source.slice(start, end));
const val = runInNewContext(`
Date.now = () => Date.UTC(2026, 11, 17, 7, 0);
${make}
const account = accounts[0];
const rank = account.ranks.find(({game}) => game === 'VALORANT');
const rows = account.matches.filter(({game}) => game === 'VALORANT').map(match => {
  const subject = match.teams.flatMap(team=>team.players).find(player=>player.self && (player.riotId ?? player.name)===account.riotId);
  const ownTeam = match.teams.find(team=>team.players.includes(subject));
  const other = match.teams.find(team=>team!==ownTeam);
  const {kills,deaths,assists,combatScore,damage,roundsPlayed,headshots,bodyshots,legshots}=subject.stats;
  return {id:match.id,map:match.map,agent:subject.agent,level:subject.accountLevel,mode:match.mode,
    summaryResult:match.result,rosterWon:ownTeam.won,score:[ownTeam.score,other.score],playedAt:match.playedAt,
    day:new Date(match.playedAtTimestamp).getUTCDate(),
    delta:Number(match.delta.split(' ')[0]), stats:{kills,deaths,assists,combatScore,damage,roundsPlayed,headshots,bodyshots,legshots}};
});
({id:account.id, riotId:account.riotId, rank, rows});
`, Object.create(null), {timeout: 1000, contextCodeGeneration: {strings:false,wasm:false}});
if (val.id !== 'own-aureline' || val.rows.map(r=>r.id).join(',')!=='v-1,v-2,v-3'
    || val.rank?.rating !== 74 || val.rows.some(row=>row.mode!=='Competitive')) throw Error('VAL reference fixture changed');
const target = new URL('../fixtures/valorant-profile-reference.json',import.meta.url);
const text = JSON.stringify(val,null,2)+'\n';
if(process.argv.includes('--check')) {
  if(readFileSync(target,'utf8')!==text) throw Error('Regenerate valorant-profile-reference.json');
} else {
  writeFileSync(target,text);
}
