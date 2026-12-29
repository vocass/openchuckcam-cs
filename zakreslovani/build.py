import sys
import subprocess,base64,pathlib
subprocess.run('npx esbuild app.js --bundle --minify --format=iife --outfile=app.min.js',shell=True,check=True)
r=lambda p:pathlib.Path(p).read_text(encoding='utf-8')
safe=lambda s:s.replace('</script','<\\/script')
w=base64.b64encode(pathlib.Path('node_modules/occt-import-js/dist/occt-import-js.wasm').read_bytes()).decode()
loader="window.__occt=(()=>{let p;return()=>p||(p=occtimportjs({wasmBinary:Uint8Array.from(atob(document.getElementById('wasm').textContent),c=>c.charCodeAt(0))}))})();"
s=(f'<script type="text/plain" id="wasm">{w}</script>\n<script>{safe(r("node_modules/occt-import-js/dist/occt-import-js.js"))}</script>\n'
   f'<script>{loader}</script>\n<script>{safe(r("app.min.js"))}</script>')
out=sys.argv[1] if len(sys.argv)>1 else 'Zakreslovani.html'
pathlib.Path(out).write_text(r('ui.html').replace('<!--SCRIPTS-->',s),encoding='utf-8')
