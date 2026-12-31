// Generate only static references to the app's already-bundled account icons.
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const dir = resolve(root, 'native/rune/src');
const leagueRoot = 'src/renderer/assets/account-icons';
const valRoot = 'src/peaks/ui/assets/riot';
const json = file => JSON.parse(readFileSync(resolve(root, file), 'utf8'));
const quote = value => JSON.stringify(value);
function entry(game, id, names, aliases, path) {
  const base = game === 'Valorant' ? valRoot + '/valorant/agents/' : leagueRoot + '/champions/';
  if (!/^[\w'-]{1,56}$/.test(id) || path !== base + id + '.png'
      || !existsSync(resolve(root, path)) || names.some(n => !n || Array.from(n).some(char => char.charCodeAt(0) < 32))) {
    throw new Error('Unverified catalog row: ' + id);
  }
  return '    Entry { game: Game::' + game + ', id: ' + quote(id) +
    ', names: [' + names.map(quote).join(', ') + '], aliases: ' + quote(aliases.join(' ')) +
    ', image: include_art!(' + quote(path) + ') },';
}
const lines = ['// Generated from the two renderer indexes. Do not edit by hand.',
               'pub(super) static PORTRAITS: &[Entry] = &['];
for (const agent of json(valRoot + '/valorant/index.json').agents
       .toSorted((a, b) => a.displayName.localeCompare(b.displayName, 'en'))) {
  const name = agent.displayName;
  lines.push(entry('Valorant', agent.uuid, [name, name, name], [name], valRoot + '/' + agent.path));
}
for (const champion of json(leagueRoot + '/index.json').champions) {
  const names = [champion.names.en, champion.names.fr, champion.names.ko];
  lines.push(entry('League', champion.id, names, [champion.id, champion.key], leagueRoot + '/' + champion.path));
}
lines.push('];', '');
const output = resolve(dir, 'native_portrait_catalog_data.rs');
const data = lines.join('\n');
if (process.argv.includes('--check')) {
  if (readFileSync(output, 'utf8') !== data) throw new Error('Bundled account portrait catalog drift');
} else {
  writeFileSync(output, data);
}
