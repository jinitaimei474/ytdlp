import test from 'node:test';import assert from 'node:assert/strict';
import {scopedCookies,belongsTo,sites} from '../extensions/edge/core.mjs';
test('extension only syncs approved domains and nonpartitioned nonexpired cookies',()=>{
 const valid={domain:'.youtube.com',name:'SID',value:'test-only',path:'/',secure:true,httpOnly:true,hostOnly:false,expirationDate:4102444800};
 const list=scopedCookies('youtube',[valid,{...valid,domain:'.google.com'},{...valid,domain:'evilyoutube.com'},{...valid,partitionKey:{topLevelSite:'https://other.test'}},{...valid,expirationDate:1}],100);
 assert.equal(list.length,1);assert.equal(list[0].name,'SID');assert.equal(list[0].storeId,undefined);
 assert.equal(belongsTo('evil.bilibili.com.evil.test','bilibili.com'),false);
 assert.deepEqual(Object.keys(sites),['bilibili','youtube','pornhub','douyin']);
});
test('background waits for host scope, syncs only enabled site and reconnects',async()=>{
 const event=()=>{const listeners=[];return {addListener:f=>listeners.push(f),emit:(...args)=>listeners.forEach(f=>f(...args))}};
 const queries=[],messages=[],ports=[];const local={};const onAlarm=event(),onChanged=event();
 globalThis.chrome={storage:{local:{get:async k=>({[k]:local[k]}),set:async v=>Object.assign(local,v)}},cookies:{getAll:async({domain})=>{queries.push(domain);return []},onChanged},alarms:{create:()=>{},onAlarm},runtime:{connectNative:()=>{const p={onMessage:event(),onDisconnect:event(),postMessage:v=>messages.push(v)};ports.push(p);return p},onMessage:event(),onInstalled:event(),onStartup:event()}};
 await import('../extensions/edge/background.mjs');
 const wait=()=>new Promise(resolve=>setTimeout(resolve,650));
 onAlarm.emit({name:'sync'});await wait();assert.deepEqual(queries,[]);
 ports[0].onMessage.emit({type:'refresh',sites:['bilibili','invalid'],request:'request-123'});await wait();assert.deepEqual(queries,['bilibili.com']);assert.equal(messages[0].site,'bilibili');assert.ok(messages[0].profile);assert.equal(messages[0].request,'request-123');
 ports[0].onMessage.emit({type:'refresh',sites:[]});await wait();onChanged.emit({cookie:{domain:'.youtube.com'}});await wait();assert.equal(queries.length,1);
 ports[0].onDisconnect.emit();await new Promise(resolve=>setTimeout(resolve,3200));onAlarm.emit({name:'sync'});await wait();assert.equal(ports.length,2);assert.equal(queries.length,1);
 delete globalThis.chrome;
});
