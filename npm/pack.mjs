// Copies what `bash build.sh` made into this package; `npm pack` runs it.
import { copyFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const at = p => fileURLToPath(new URL(p, import.meta.url));
mkdirSync(at('lib'), { recursive: true });
for (const f of ['pixforge.js', 'pixforge_bg.wasm']) copyFileSync(at('../web/' + f), at('lib/' + f));
for (const f of ['README.md', 'LICENSE', 'LICENSE-THIRD-PARTY']) copyFileSync(at('../' + f), at(f));
