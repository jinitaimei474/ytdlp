import {cp,mkdir} from 'node:fs/promises';
import path from 'node:path';
const root=path.resolve(import.meta.dirname,'..');
const target=path.join(root,'src-tauri/resources/edge-extension');
await mkdir(target,{recursive:true});
for(const file of ['manifest.json','core.mjs','background.mjs','popup.html','popup.mjs'])await cp(path.join(root,'extensions/edge',file),path.join(target,file));
