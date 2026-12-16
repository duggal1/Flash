// Optional standalone browser preview. Desktop IPC stays inactive outside Tauri.
import {readFileSync,writeFileSync} from 'node:fs'
const read=p=>readFileSync('dist/'+p,'utf8')
const data=(p,type)=>'data:'+type+';base64,'+readFileSync('dist/'+p).toString('base64')
const output=read('index.html')
.replace(/<link rel="stylesheet" crossorigin href="\/([^"]+)">/,(_,path)=>'<style>'+read(path).replace(/url\(\/?(assets\/[^)]+\.woff2)\)/g,(_,p)=>'url('+data(p,'font/woff2')+')')+'</style>')
.replace(/<script type="module" crossorigin src="\/([^"]+)"><\/script>/,(_,path)=>'<script type="module">'+read(path).replaceAll('</script','<\\/script')+'</script>')
writeFileSync('Preview.html',output.replaceAll('/logo.svg',()=>data('logo.svg','image/svg+xml')))
