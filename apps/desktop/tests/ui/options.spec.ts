import {test,expect} from '@playwright/test';
test('manual parsing waits for explicit options and submits chosen quality and extras',async({page})=>{
 await page.addInitScript(()=>{
  const state:any={jobs:[],settings:{downloadDir:'D:/Videos',preset:'sourceBest',autoCaptureEnabled:false},engines:{},dataDir:'D:/data'};
  (window as any).calls=[];
  (window as any).__TAURI_INTERNALS__={invoke:async(cmd:string,args:any)=>{
   (window as any).calls.push({cmd,args});
   if(cmd==='snapshot')return structuredClone(state);
   if(cmd==='prepare_download'){state.jobs=[{id:'draft',sourceUrl:args.url,preset:'sourceBest',title:'中文测试视频',status:'awaiting_options',configure:true,attempt:1,createdAt:1,downloadDir:'D:/Videos',options:{description:false,subtitles:[]},availableFormats:[{id:'v720',width:1280,height:720,fps:60,vcodec:'av1',acodec:'none',ext:'mp4'},{id:'v4k',width:2160,height:3840,fps:30,vcodec:'vp9',acodec:'none',ext:'webm'}],availableSubtitles:[{language:'zh-Hans',automatic:false,name:'中文'},{language:'en',automatic:true,name:'English'}]}];return 'draft'}
   if(cmd==='confirm_download'){state.jobs[0].status='queued';state.jobs[0].configure=false;return 'draft'}
   return null;
  },transformCallback:()=>1};
 });
 await page.goto('/');await page.getByLabel('视频链接').fill('https://example.com/v');
 await page.getByRole('button',{name:'解析链接'}).click();
 const dialog=page.getByRole('dialog',{name:'下载选项'});
 await expect(dialog).toContainText('中文测试视频');
 await dialog.getByLabel('本次画质').focus();
 await page.waitForTimeout(850);
 await expect(dialog.getByLabel('本次画质')).toBeFocused();
 expect(await page.evaluate(()=>(window as any).calls.some((c:any)=>c.cmd==='confirm_download'||c.cmd==='submit'))).toBe(false);
 await dialog.getByLabel('本次画质').selectOption('format:v720');
 await dialog.getByLabel('下载字幕', {exact:true}).check();
 await dialog.getByLabel('中文 · 网站字幕').check();
 await dialog.getByLabel('保存视频简介').check();
 await dialog.getByRole('button',{name:'开始下载'}).click();
 await expect(dialog).not.toBeVisible();
 const call=await page.evaluate(()=>(window as any).calls.find((c:any)=>c.cmd==='confirm_download'));
 expect(call.args).toMatchObject({id:'draft',preset:'format:v720',options:{description:true,subtitles:[{language:'zh-Hans',automatic:false}]},downloadDir:'D:/Videos'});
});
