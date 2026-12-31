// Extract the bounded VALORANT v-1 demo from the same declarations as Electron.
// Never import the application or read an account directory.
import { readFileSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { runInNewContext } from 'node:vm';
const project = new URL('../../../', import.meta.url);
const read = path => readFileSync(new URL(path, project), 'utf8');
const bridge = read('src/renderer/bridge.ts');
const first = bridge.indexOf('const valorantMatchTeams:');
const last = bridge.indexOf('const followed: Player[]');
if (first < 0 || last <= first) throw Error('Electron fixture boundaries changed');
const index = JSON.parse(read('src/peaks/ui/assets/riot/valorant/index.json'));
const order = read('src/renderer/matchCardOrder.ts')
  .replace(/^import .*$/gm, '').replace(/^export /gm, '');
const fixture = runInNewContext(`
Date.now = () => Date.UTC(2026, 11, 17, 7, 0);
${stripTypeScriptTypes(bridge.slice(first,last))}
${stripTypeScriptTypes(order)}
const match = accounts[0].matches.find(({id}) => id === 'v-1');
const aligned = alignValorantMatchup(match.teams[0].players,match.teams[1].players);
const chosen = (obj,keys) => Object.fromEntries(keys.flatMap(k => obj?.[k] === undefined ? [] : [[k,obj[k]]]));
const metrics = ['kills','deaths','assists','damage','roundsPlayed','combatScore','headshots','bodyshots','legshots',
  'roundKills','weaponUsage','matchesPlayed','wins','recentKda'];
const fields = ['name','riotId','hidden','self','agent','rank','rankTier','accountLevel','currentRank','currentRankTier',
  'peakRank','peakRankTier','peakRankSeason','partyId','score'];
({
  ...chosen(match,['id','game','result','map','mode','score','duration','playedAt','delta']),
  teams: match.teams.map((team,i) => ({
    ...chosen(team,['name','score','won']),
    players: aligned[i].map(player => ({
      ...chosen(player,fields), stats:chosen(player.stats,metrics), overallStats:chosen(player.overallStats,metrics),
    }))
  }))
})
`, {valorantIndex: index}, {timeout: 1000,contextCodeGeneration:{strings:false,wasm:false}});
if (fixture.id !== 'v-1' || fixture.game !== 'VALORANT' || fixture.map !== 'Abyss' || fixture.duration !== '34:12'
    || fixture.teams.length !== 2 || fixture.teams.some(team => team.players.length !== 5)) {
  throw Error('Not the reference Abyss report');
}
const out = new URL('../fixtures/valorant-abyss-report.json', import.meta.url);
const expected = JSON.stringify(fixture) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(out,'utf8') !== expected) throw Error('Regenerate native Abyss report fixture');
} else {
  writeFileSync(out,expected);
}
