// node scripts/test_legacy_update.mjs <github assets> [unpacked legacy fixture]
// A fixture contains resources/app.asar, resources/app-update.yml and the
// matching public Peaks-Setup-<version>-x64.exe and .exe.blockmap files.
// Use the real PeaksUpdater and its library version. Only the HTTP
// transport and the final OS process handoff are replaced. No installation.
import {createRequire} from 'node:module'
import assert from 'node:assert/strict'
import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import os from 'node:os'
import {once} from 'node:events'
import {setTimeout as delay} from 'node:timers/promises'

const load = createRequire(import.meta.url)
const asar = load('@electron/asar')
const fixture = process.argv[3] && path.resolve(process.argv[3])
const resources = fixture
  ? path.join(fixture, 'resources')
  : path.join(process.env.LOCALAPPDATA, 'Programs/peaks-desktop/resources')
const archive = path.join(resources, 'app.asar')
const old = JSON.parse(asar.extractFile(archive, 'package.json'))
const target = path.resolve(process.argv[2])
const version = load('../package.json').version
const name = 'Peaks-Setup-' + version + '-x64.exe'
assert.equal(old.dependencies['electron-updater'],load('electron-updater/package.json').version)
const { NsisUpdater, CancellationToken } = load('electron-updater')
const { ElectronHttpExecutor } = load('electron-updater/out/electronHttpExecutor')
for(const moduleName of ['AppUpdater','BaseUpdater','NsisUpdater','providers/GitHubProvider']) {
  const relative = 'electron-updater/out/'+moduleName+'.js'
  assert.deepEqual(asar.extractFile(archive,path.join('node_modules',relative)),fs.readFileSync(load.resolve(relative)))
}

async function test(withCache) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(),'peaks-check-'))
  const code = path.join(dir,'appUpdater.cjs')
  fs.writeFileSync(code, asar.extractFile(archive,'dist-electron/appUpdater.js'))
  const { PeaksUpdater, PEAKS_RELEASE_PROVIDER } = load(code)
  const base = '/wasd-c/peaks/releases'
  let requests = 0, ranges = 0
  const server = http.createServer((req,res)=>{
    const url = new URL(req.url,'http://127.0.0.1').pathname
    if(url===base+'.atom') return res.end('<feed><entry><link href="https://github.com'+base+'/tag/v'+version+'"/><title>Peaks</title><content>Upgrade</content></entry></feed>')
    if(url===base+'/latest')return res.end(JSON.stringify({tag_name:'v'+version}))
    const file = path.basename(url)
    if(!['latest.yml',name,name+'.blockmap'].includes(file) || url!==base+'/download/v'+version+'/'+file) {
      res.writeHead(404);return res.end()
    }
    const source=path.join(target,file)
    const size=fs.statSync(source).size
    const range=/^bytes=(\d+)-(\d+)$/i.exec(req.headers.range||'')
    if(file===name) requests++
    if(range){
      const start=Number(range[1]),end=Number(range[2])
      ranges++
      res.writeHead(206,{'Content-Range':'bytes '+start+'-'+end+'/'+size,'Content-Length':end-start+1,'Accept-Ranges':'bytes'})
      return fs.createReadStream(source,{start,end}).pipe(res)
    }
    res.setHeader('Content-Length',size)
    fs.createReadStream(source).pipe(res)
  })
  server.listen(0,'127.0.0.1')
  await once(server,'listening')
  const cache='peaks-desktop-updater'
  if(withCache){
    fs.mkdirSync(path.join(dir,cache))
    const original = 'Peaks-Setup-' + old.version + '-x64.exe'
    for(const [f,source] of [['current.blockmap',original+'.blockmap'],['installer.exe',original]]) {
      const file = fixture ? path.join(fixture,source) : path.join(process.env.LOCALAPPDATA,cache,f)
      fs.copyFileSync(file, path.join(dir,cache,f))
    }
  }
  const app = {version:old.version, name:old.name, isPackaged:true, whenReady:async()=>{},
    baseCachePath:dir,userDataPath:dir,appUpdateConfigPath:path.join(resources,'app-update.yml')}
  const driver = new NsisUpdater(null,app)
  const executor=new ElectronHttpExecutor()
  executor.createRequest=(options,cb)=>{
    assert.equal(options.hostname || options.host,'github.com')
    return http.request({agent:false,host:'127.0.0.1',port:server.address().port,path:options.path,headers:options.headers},cb)
  }
  driver.httpExecutor=executor
  driver.setFeedURL(PEAKS_RELEASE_PROVIDER)
  const phases=[], calls=[]
  driver.on('error',e=>console.error(e.message))
  driver.spawnLog=async (file,args)=>{calls.push({file,args})}
  // Keep the genuine install path and NSIS argument builder, without quitting Electron.
  driver.quitAndInstall=(silent,relaunch)=>assert(driver.install(silent,relaunch))
  const updater = new PeaksUpdater(driver,old.version,()=>new CancellationToken(),phase=>phases.push(phase))
  try{
    await updater.check()
    assert.equal(updater.snapshot().phase,'available')
    assert.equal(updater.snapshot().version,version)
    updater.install()
    for(let i=0;i<500 && calls.length===0 && updater.snapshot().phase!=='error';i++)await delay(60)
    assert.equal(calls.length,1,JSON.stringify(updater.snapshot()))
    assert.deepEqual(calls[0].args,['--updated','/S','--force-run'])
    assert.equal(path.basename(calls[0].file),name)
    assert(fs.readFileSync(calls[0].file).equals(fs.readFileSync(path.join(target,name))))
    assert.equal(updater.snapshot().phase,'installing')
    assert(withCache ? ranges>0 : requests===1)
    console.log({from:old.version,to:version,withCache,requests,ranges,phases:[...new Set(phases)],args:calls[0].args})
  }finally{
    updater.dispose()
    server.close()
    fs.rmSync(dir,{recursive:true,force:true})
  }
}
test(false).then(()=>test(true)).catch(e=>{console.error(e);process.exitCode=1})
