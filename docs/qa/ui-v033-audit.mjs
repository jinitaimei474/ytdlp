import {chromium} from '../../apps/desktop/node_modules/playwright/index.mjs';
import {mkdirSync,writeFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const out='output/playwright/v033';mkdirSync(out,{recursive:true});
const browser=await chromium.launch({executablePath:'C:/Program Files/Google/Chrome/Application/chrome.exe'});
const results=[];
try {
for(const reducedMotion of ['reduce','no-preference']) for(const theme of ['light','dark']) for(const scale of [1,1.5,2]) {
 const page=await browser.newPage({viewport:{width:Math.round(1120/scale),height:Math.round(760/scale)},deviceScaleFactor:scale,colorScheme:theme,reducedMotion});
 const errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.addInitScript(()=>{
  const base={sourceUrl:'https://example.com/ui-fixture',preset:'sourceBest',attempt:1,createdAt:1,source:'UI 测试',downloadDir:'D:/Videos/中文目录/较长的保存位置',selection:{width:3840,height:2160,fps:60,vcodec:'vp9',acodec:'opus',container:'mkv',audio:true}};
  const state={settings:{downloadDir:'D:/Videos/中文目录/较长的保存位置',preset:'sourceBest',autoCaptureEnabled:true},engines:{'yt-dlp':'UI fixture'},dataDir:'D:/Data/UI-fixture',jobs:[
   {...base,id:'a',status:'downloading',title:'山间的风与光 · 2160p 原始画质（界面测试数据）',progress:{downloaded_bytes:400000000,total_bytes:1000000000,speed:12000000,eta:50}},
   {...base,id:'b',status:'verifying',title:'正在验证音视频流 · 不提前报告完成',progress:{speed:8888888,eta:12345}},
   {...base,id:'c',status:'failed',title:'网络连接暂时中断 · 可以重试',error:'无法连接视频来源，请检查网络后重试。此处为界面测试错误。'},
   {...base,id:'d',status:'completed',title:'保存完成的中文视频 · 历史测试数据',outputPath:'D:/Videos/sample/video.mkv'},
   {...base,id:'e',status:'awaiting_options',title:'自定义画质与附加文件 · 超长标题测试超长标题测试超长标题测试',availableFormats:[{id:'4k',width:3840,height:2160,fps:60,vcodec:'vp9',acodec:'none',ext:'webm'}],availableSubtitles:[{language:'zh',name:'中文',automatic:false},{language:'en',name:'English',automatic:true}],options:{subtitles:[],description:false}}
  ]};
  window.__fixture=state;window.__TAURI_INTERNALS__={invoke:async cmd=>cmd==='snapshot'?structuredClone(state):null,transformCallback:()=>1};
 });
 await page.goto('http://127.0.0.1:1420');await page.locator('.card').first().waitFor();
 // Effective CSS viewport shrinks at display scaling; CSS zoom alone does not trigger media queries.
 const overflow=()=>page.evaluate(()=>document.documentElement.scrollWidth>innerWidth);
 assert.equal(await overflow(),false,`queue overflow ${theme}/${scale}`);
 assert.equal(await page.getByText('剩余 12345 秒',{exact:false}).count(),0);
 assert.equal(await page.locator('progress[value="40"]').count(),1);
 assert.equal(await page.locator('progress:not([value])').count(),1);
 await page.screenshot({path:`${out}/${theme}-${scale}-queue.png`,fullPage:true});
 const contrast=await page.evaluate(()=>{
  const root=getComputedStyle(document.documentElement),rgb=s=>s.match(/[\d.]+/g).slice(0,3).map(Number);
  const color=n=>{const el=document.createElement('span');el.style.color=root.getPropertyValue(n);document.body.append(el);const c=rgb(getComputedStyle(el).color);el.remove();return c};
  const lum=c=>c.map(n=>n/255).map(n=>n<=.04045?n/12.92:((n+.055)/1.055)**2.4).reduce((s,v,i)=>s+v*[.2126,.7152,.0722][i],0);
  const ratio=(a,b)=>{const x=lum(color(a)),y=lum(color(b));return (Math.max(x,y)+.05)/(Math.min(x,y)+.05)};
  return Object.fromEntries([['--ink','--card'],['--muted','--bg'],['--muted','--card'],['--muted','--surface'],['--accent','--tint'],['--on-accent','--accent'],['--success','--success-bg'],['--danger','--danger-bg'],['--warning','--warning-bg'],['--side-muted','--sidebar']].map(([a,b])=>[a+'/'+b,ratio(a,b)]));
 });
 assert.ok(Object.values(contrast).every(x=>x>=4.5),JSON.stringify(contrast));
 await page.getByRole('button',{name:'选择下载选项',exact:true}).click();const dialog=page.getByRole('dialog',{name:'下载选项'});await dialog.waitFor();
 await page.getByLabel('下载字幕',{exact:true}).check();await page.getByLabel('中文 · 网站字幕').check();
 assert.equal(await overflow(),false,`drawer overflow ${theme}/${scale}`);
 assert.ok(await page.locator('main').evaluate(el=>el.inert));
 await dialog.getByRole('button',{name:'开始下载'}).focus();await page.keyboard.press('Tab');assert.ok(await dialog.getByRole('button',{name:'关闭下载选项'}).evaluate(el=>el===document.activeElement));
 await page.screenshot({path:`${out}/${theme}-${scale}-options.png`});
 await page.keyboard.press('Escape');await dialog.waitFor({state:'hidden'});
 assert.ok(await page.getByRole('button',{name:'选择下载选项',exact:true}).evaluate(el=>el===document.activeElement),'focus restored');
 await page.getByRole('button',{name:'下载历史',exact:true}).click();await page.locator('.card').filter({hasText:'保存完成的中文视频'}).getByRole('button',{name:'详情',exact:true}).click();
 await page.getByRole('dialog',{name:'任务详情'}).waitFor();assert.equal(await overflow(),false);await page.keyboard.press('Escape');
 await page.getByRole('button',{name:'偏好设置',exact:true}).click();await page.getByRole('heading',{name:'网站登录'}).waitFor();assert.equal(await overflow(),false,`settings overflow ${theme}/${scale}`);
 if(scale===1)await page.screenshot({path:`${out}/${theme}-settings.png`,fullPage:true});
 assert.equal(errors.length,0,errors.join('\n'));results.push({theme,scale,reducedMotion,contrast,queue:true,options:true,focusTrap:true,focusRestore:true,history:true,settings:true,pageErrors:errors});await page.close();
}
writeFileSync(`${out}/audit.json`,JSON.stringify(results,null,2));console.log(`PASS ${results.length} theme/scale combinations: queue/options/history/settings, contrast, keyboard, no overflow`);
} finally { await browser.close(); }
