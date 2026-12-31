// Project only named, source-controlled Electron demo declarations. No Electron,
// renderer imports, profiles, filesystem scan or network access.
import { readFileSync, writeFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { runInNewContext } from 'node:vm';
const source = readFileSync(new URL('../../../src/renderer/bridge.ts', import.meta.url), 'utf8');
const start = source.indexOf('const valorantMatchTeams:');
const end = source.indexOf('const followed: Player[]');
if (start < 0 || end <= start) throw Error('Electron fixture boundaries changed');
const make = stripTypeScriptTypes(source.slice(start, end));
const rows = runInNewContext(`
Date.now = () => Date.UTC(2026, 11, 17, 7, 0);
${make}
accounts[0].matches.map(({id, game, result, score, mode, map, playedAt, playedAtTimestamp,
  duration, durationSeconds, delta, teams}) => ({
  id, game, result, score, mode, map, playedAt, playedAtTimestamp, duration, durationSeconds, delta,
  teams: (teams ?? []).map(({name, score, won, players}) => ({
    name, score, won, players: players.map(({name, riotId, hidden, self, agent, score, stats}) => ({
      name, riotId, hidden, self, agent, score, stats: stats && Object.fromEntries(
        Object.entries(stats).filter(([key]) => [
          'kills', 'deaths', 'assists', 'combatScore', 'roundsPlayed', 'damage', 'minions', 'gold', 'vision', 'level', 'placement'
        ].includes(key)))
    }))
  }))
}))
`, Object.create(null), {timeout: 1000, contextCodeGeneration: {strings: false, wasm: false}});
if (rows.length !== 9 || rows[0].id !== 'v-1' || rows[3].id !== 'lol-profile-0' || rows[6].id !== 'tft-profile-0') throw Error('Electron fixture content changed');
const url = new URL('../fixtures/player-history.json', import.meta.url);
const result = JSON.stringify(rows) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(url, 'utf8') !== result) throw Error('Regenerate player-history.json from Electron fixtures');
} else {
  writeFileSync(url, result);
}
