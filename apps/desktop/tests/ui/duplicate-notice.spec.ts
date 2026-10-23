import {test,expect} from '@playwright/test';
test('completed duplicate explains result and opens existing history item',async({page})=>{
 await page.addInitScript(()=>{
  const state:any={jobs:[{id:'existing',title:'已保存的视频',sourceUrl:'https://example.com/v',preset:'sourceBest',status:'completed',attempt:1,createdAt:1,outputPath:'D:/Videos/existing.mkv'}],settings:{downloadDir:'D:/Videos',preset:'sourceBest',autoCaptureEnabled:true},engines:{},dataDir:'D:/data'};
  (window as any).__TAURI_INTERNALS__={invoke:async(cmd:string,args:any)=>{
   if(cmd==='snapshot')return state;
   if(cmd==='prepare_download'){state.jobs.push({id:'draft',title:'已保存的视频',sourceUrl:args.url,preset:'sourceBest',status:'awaiting_options',configure:true,downloadDir:'D:/Videos',attempt:1,createdAt:2,availableFormats:[],availableSubtitles:[],options:{description:false,subtitles:[]}});return 'draft'}
   if(cmd==='confirm_download'){state.jobs[1].status='canceled';state.notice={id:'notice-1',jobId:'existing',kind:'completed_duplicate',message:'此视频已下载完成，未重复下载。可查看已有文件，或在历史中选择重新下载。'};return 'existing'}
   if(cmd==='dismiss_notice'){if(args.id===state.notice?.id)state.notice=null;return}
  },transformCallback:()=>1};
 });
 await page.goto('/');await page.getByLabel('视频链接').fill('https://example.com/v');await page.getByRole('button',{name:'解析链接'}).click();
 await page.getByRole('dialog',{name:'下载选项'}).getByRole('button',{name:'开始下载'}).click();
 await expect(page.getByRole('dialog',{name:'下载选项'})).not.toBeVisible();
 await expect(page.getByRole('status')).toContainText('已下载完成');
 await page.getByRole('button',{name:'查看已有任务'}).click();
 await expect(page.getByRole('heading',{name:'下载历史',exact:true})).toBeVisible();
 await expect(page.getByRole('dialog',{name:'任务详情'})).toContainText('已保存的视频');
});
