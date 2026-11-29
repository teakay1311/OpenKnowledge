import {expect,it} from 'vitest';
import {DeferredPauses} from '../../src/lib/learning/deferred-pauses';
it('retains distinct unconfirmed receipts for one session and removes only the confirmed receipt',()=>{
 let generation='A';const registry=new DeferredPauses<{generation:string;sessionId:string;requestId:string;segmentMs:number}>(()=>generation);
 const first={generation:'A',sessionId:'old',requestId:'first',segmentMs:5000};const second={generation:'A',sessionId:'old',requestId:'second',segmentMs:3000};const cleanup={generation:'A',sessionId:'old',requestId:'cleanup',segmentMs:0};
 registry.add(first);registry.add(second);registry.add(cleanup);registry.add(first);
 expect(registry.list('old')).toEqual([first,second,cleanup]);registry.remove(second);expect(registry.list('old')).toEqual([first,cleanup]);expect(registry.list('other')).toEqual([]);
 generation='B';registry.clear();expect(registry.add(first)).toBe(false);expect(registry.list('old')).toEqual([]);
});
