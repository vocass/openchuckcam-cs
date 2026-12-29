import * as THREE from 'three';
import {OrbitControls} from 'three/addons/controls/OrbitControls.js';
import {STLLoader} from 'three/addons/loaders/STLLoader.js';
const $=s=>document.querySelector(s), V=(...a)=>new THREE.Vector3(...a), f=v=>(Math.abs(v)<5e-4?0:v).toFixed(3);
const view=$('#view');
const renderer=new THREE.WebGLRenderer({antialias:true,preserveDrawingBuffer:true});renderer.localClippingEnabled=true;renderer.setClearColor(0x1e2329);view.prepend(renderer.domElement);
const scene=new THREE.Scene(), cam=new THREE.OrthographicCamera(-50,50,50,-50,-2000,4000);cam.up.set(0,0,1);
const controls=new OrbitControls(cam,renderer.domElement);
scene.add(new THREE.HemisphereLight(0xffffff,0x404050,2.2));const dl=new THREE.DirectionalLight(0xffffff,1.2);dl.position.set(1,-2,3);scene.add(dl);
const axes=new THREE.AxesHelper(20);scene.add(axes);
const axis=new THREE.Line(new THREE.BufferGeometry().setFromPoints([V(-300,0,0),V(60,0,0)]),new THREE.LineDashedMaterial({color:0x888888,dashSize:2,gapSize:1.5}));axis.computeLineDistances();scene.add(axis);
const marksG=new THREE.Group(), pathG=new THREE.Group(), tmpG=new THREE.Group();scene.add(marksG,pathG,tmpG);
const clip=new THREE.Plane(V(-1,0,0),1e9);
const S={name:'',raw:null,rot:new THREE.Matrix4(),off:[0,0,0],items:[],gcode:null,gname:'',nid:1};
let mesh=null,edges=null,geo=null,faceOf=null,faces=[],fedges=[],tool='view',pend=[],moves=[];
const KINDS={clamp:['Upnutí',0xf0a020],forbid:['Zakázaná zóna',0xe03030],fix:['Upravit G-kód',0xd040e0],pocket:['Obrobit (kapsa)',0x30c060],measure:['Vzdálenost',0x40d0ff],dia:['Průměr',0x40d0ff],point:['Bod',0xffffff],draw:['Kresba',0xffff40],note:['Poznámka',0xd040e0]};
const TOOLS=[['view','🖐 Prohlížet','Levé tlačítko otáčí, pravé posouvá, kolečko přibližuje.'],
['point','📍 Bod','Klikni na model. Uloží se přesné souřadnice.'],
['measure','📏 Vzdálenost','Klikni na dva body.'],
['dia','⭕ Průměr','Klikni na kruhovou hranu (díru). Když hrana není kruh, klikni postupně na 3 body kružnice.'],
['clamp','🗜 Upnutí','Klikni na dva body: rozsah X, kde díl drží sklíčidlo nebo čelisti. Čísla pak můžeš opravit vpravo.'],
['forbid','⛔ Zóna','Klikni na dva protilehlé rohy kvádru, kam nástroj nesmí. Čísla pak můžeš opravit vpravo.'],
['fforbid','⛔ Plocha','Klikni na plochu, na kterou nástroj nesmí. Další klik na ni ji odebere.'],
['fpocket','🟩 Kapsa','Klikni na plochy, které se mají obrobit (dno a stěny kapsy).'],
['draw','✏ Kreslit','Táhni levým tlačítkem po modelu. Otáčet můžeš po přepnutí na Prohlížet.'],
['note','💬 Poznámka','Klikni na model nebo na dráhu G-kódu a vpravo napiš, co se ti nelíbí.']];
for(const [id,label,hint] of TOOLS){const b=document.createElement('button');b.textContent=label;b.dataset.tool=id;b.onclick=()=>setTool(id);$('#tools').append(b)}
function setTool(t){tool=t;pend=[];tmpG.clear();document.querySelectorAll('[data-tool]').forEach(b=>b.classList.toggle('on',b.dataset.tool===t));$('#hint').textContent=TOOLS.find(x=>x[0]===t)[2];
controls.mouseButtons.LEFT=t==='draw'?null:THREE.MOUSE.ROTATE}
function resize(){const w=view.clientWidth,h=view.clientHeight;renderer.setSize(w,h);const a=w/h,s=cam.userData.s||40;cam.left=-s*a;cam.right=s*a;cam.top=s;cam.bottom=-s;cam.updateProjectionMatrix()}
function fit(dir){const b=mesh?new THREE.Box3().setFromObject(mesh):new THREE.Box3(V(-20,-20,-20),V(20,20,20));const c=b.getCenter(V()),r=b.getSize(V()).length()/2;
if(!dir)dir=cam.position.clone().sub(controls.target).normalize();cam.userData.s=r*1.05;cam.zoom=1;controls.target.copy(c);cam.position.copy(c).addScaledVector(dir,500);cam.up.set(0,0,1);if(Math.abs(dir.z)>0.99)cam.up.set(0,1,0);cam.lookAt(c);resize();controls.update()}
document.querySelectorAll('[data-view]').forEach(b=>b.onclick=()=>fit({front:V(0,-1,0),top:V(0,-0.001,1).normalize(),end:V(1,0,0),iso:V(1,-1.4,0.9).normalize(),fit:null}[b.dataset.view]));
/* ---------- model ---------- */
async function loadModel(name,buf){let pos,fr=null;
 if(/\.stl$/i.test(name)){const g=new STLLoader().parse(buf);pos=Float64Array.from(g.attributes.position.array)}
 else{$('#info').textContent='Načítám STEP…';await new Promise(r=>setTimeout(r,30));const occt=await window.__occt();const res=occt.ReadStepFile(new Uint8Array(buf),{linearUnit:'millimeter',linearDeflectionType:'absolute_value',linearDeflection:0.005,angularDeflection:0.1});
  if(!res.success||!res.meshes.length)throw new Error('STEP se nepodařilo načíst');const P=[];fr=[];
  for(const m of res.meshes){const p=m.attributes.position.array,ix=m.index.array,base=P.length/9;for(const i of ix)P.push(p[3*i],p[3*i+1],p[3*i+2]);for(const bf of m.brep_faces)fr.push([base+bf.first,base+bf.last])}
  pos=Float64Array.from(P)}
 S.name=name;S.raw={pos,fr};S.items=[];S.rot.identity();S.off=[0,0,0];
 /* nejdelsi rozmer polozit do X, volny konec na X0, stred na osu */
 const b=new THREE.Box3().setFromArray(pos),s=b.getSize(V());if(s.z>s.x&&s.z>=s.y)S.rot.makeRotationY(Math.PI/2);else if(s.y>s.x)S.rot.makeRotationZ(-Math.PI/2);
 autoOffset();build();fit(V(0,-1,0));renderList()}
function autoOffset(){const b=new THREE.Box3().setFromArray(S.raw.pos).applyMatrix4(S.rot),c=b.getCenter(V());S.off=[-b.max.x,-c.y,-c.z].map(v=>Math.round(v*1e4)/1e4);$('#ox').value=S.off[0];$('#oy').value=S.off[1];$('#oz').value=S.off[2]}
function build(){const src=S.raw.pos,n=src.length/3,p=new Float32Array(src.length),v=V();for(let i=0;i<n;i++){v.set(src[3*i],src[3*i+1],src[3*i+2]).applyMatrix4(S.rot);p[3*i]=v.x+S.off[0];p[3*i+1]=v.y+S.off[1];p[3*i+2]=v.z+S.off[2]}
 if(mesh){scene.remove(mesh,edges);mesh.geometry.dispose();edges.geometry.dispose()}
 geo=new THREE.BufferGeometry();geo.setAttribute('position',new THREE.BufferAttribute(p,3));geo.computeVertexNormals();geo.setAttribute('color',new THREE.BufferAttribute(new Float32Array(p.length).fill(0.65),3));
 mesh=new THREE.Mesh(geo,new THREE.MeshStandardMaterial({vertexColors:true,metalness:0.2,roughness:0.6,side:THREE.DoubleSide,clippingPlanes:[clip],polygonOffset:true,polygonOffsetFactor:1,polygonOffsetUnits:1}));
 topology();edges=new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(fedges.flatMap(e=>[e.a,e.b])),new THREE.LineBasicMaterial({color:0x101418,clippingPlanes:[clip]}));scene.add(mesh,edges);
 const s=new THREE.Box3().setFromObject(mesh);$('#dims').textContent=`X ${f(s.min.x)} až ${f(s.max.x)} · Y ${f(s.min.y)} až ${f(s.max.y)} · Z ${f(s.min.z)} až ${f(s.max.z)}`;paint();drawMarks();cutUpdate()}
function topology(){const p=geo.attributes.position.array,nt=p.length/9,ids=new Map(),vid=new Int32Array(nt*3),verts=[];
 for(let i=0;i<nt*3;i++){const k=Math.round(p[3*i]*2000)+','+Math.round(p[3*i+1]*2000)+','+Math.round(p[3*i+2]*2000);let id=ids.get(k);if(id===undefined){id=verts.length;ids.set(k,id);verts.push(V(p[3*i],p[3*i+1],p[3*i+2]))}vid[i]=id}
 const nrm=[],em=new Map();for(let t=0;t<nt;t++){const [a,b,c]=[0,1,2].map(j=>verts[vid[3*t+j]]);nrm.push(b.clone().sub(a).cross(c.clone().sub(a)).normalize());
  for(let j=0;j<3;j++){const u=vid[3*t+j],w=vid[3*t+(j+1)%3],k=u<w?u+'_'+w:w+'_'+u;(em.get(k)||em.set(k,{u,w,t:[]}).get(k)).t.push(t)}}
 faceOf=new Int32Array(nt).fill(-1);faces=[];
 if(S.raw.fr){for(const [a,b] of S.raw.fr){const l=[];for(let t=a;t<=b;t++){faceOf[t]=faces.length;l.push(t)}faces.push(l)}}
 else{const adj=Array.from({length:nt},()=>[]);for(const e of em.values())if(e.t.length===2&&nrm[e.t[0]].dot(nrm[e.t[1]])>Math.cos(25*Math.PI/180)){adj[e.t[0]].push(e.t[1]);adj[e.t[1]].push(e.t[0])}
  for(let t=0;t<nt;t++)if(faceOf[t]<0){const l=[t];faceOf[t]=faces.length;for(let i=0;i<l.length;i++)for(const o of adj[l[i]])if(faceOf[o]<0){faceOf[o]=faces.length;l.push(o)}faces.push(l)}}
 fedges=[];for(const e of em.values()){const sharp=e.t.length!==2||(S.raw.fr?faceOf[e.t[0]]!==faceOf[e.t[1]]:nrm[e.t[0]].dot(nrm[e.t[1]])<Math.cos(25*Math.PI/180));
  if(sharp)fedges.push({u:e.u,w:e.w,a:verts[e.u],b:verts[e.w],key:[...new Set(e.t.map(t=>faceOf[t]))].sort().join('-')})}}
function circleFrom3(a,b,c){const u=b.clone().sub(a),w=c.clone().sub(a),n=u.clone().cross(w),d=2*n.lengthSq();if(d<1e-9)return null;
 const o=n.clone().cross(u).multiplyScalar(w.lengthSq()).add(w.clone().cross(n).multiplyScalar(u.lengthSq())).divideScalar(d);return{c:o.clone().add(a),r:o.length(),n:n.normalize()}}
function edgeCircle(e0){/* souvisly retez hran mezi stejnymi plochami */
 if(!fedges.adj){fedges.adj=new Map();for(const e of fedges)for(const v of [e.u,e.w]){const k=e.key+':'+v;(fedges.adj.get(k)||fedges.adj.set(k,[]).get(k)).push(e)}}
 const used=new Set([e0]);for(const e of used)for(const v of [e.u,e.w])for(const o of fedges.adj.get(e.key+':'+v))used.add(o);
 const m=new Map();for(const e of used){m.set(e.u,e.a);m.set(e.w,e.b)}const P=[...m.values()];if(P.length<6)return null;
 const k=P.length,c=circleFrom3(P[0],P[Math.floor(k/3)],P[Math.floor(2*k/3)])||null;if(!c)return null;
 const sorted=c;let err=0;for(const p of P){const d=p.clone().sub(sorted.c),h=d.dot(c.n),rr=d.addScaledVector(c.n,-h).length();err=Math.max(err,Math.abs(rr-c.r),Math.abs(h))}
 return err<0.02?c:null}
/* ---------- vyber bodu ---------- */
const ray=new THREE.Raycaster();
function px(p){const q=p.clone().project(cam);return[(q.x+1)/2*view.clientWidth,(1-q.y)/2*view.clientHeight]}
function hit(ev){if(!mesh)return null;const r=view.getBoundingClientRect(),m=new THREE.Vector2((ev.clientX-r.left)/r.width*2-1,-(ev.clientY-r.top)/r.height*2+1);ray.setFromCamera(m,cam);
 const h=ray.intersectObject(mesh).find(h=>clip.distanceToPoint(h.point)>=-1e-6);const mx=ev.clientX-r.left,my=ev.clientY-r.top,dist=p=>{const [x,y]=px(p);return Math.hypot(x-mx,y-my)};
 if(!h){/* klik na obrys: nejblizsi vrchol ci hrana, pri prekryvu ten blizsi ke kamere */
  const dirv=cam.getWorldDirection(V());let bv=null,bs=1e9,kind='',ed=null;
  for(const e of fedges){const [x1,y1]=px(e.a),[x2,y2]=px(e.b),dx=x2-x1,dy=y2-y1,t=Math.max(0,Math.min(1,((mx-x1)*dx+(my-y1)*dy)/(dx*dx+dy*dy||1)));if(Math.hypot(x1+t*dx-mx,y1+t*dy-my)>9)continue;
   for(const [q,k,pen] of [[e.a,'vrchol',0],[e.b,'vrchol',0],[e.a.clone().lerp(e.b,t),'hrana',3]]){const d=dist(q);if(d>9||clip.distanceToPoint(q)<-1e-6)continue;const sc=d+pen+q.dot(dirv)*1e-3;if(sc<bs){bs=sc;bv=q.clone();kind=k;ed=e}}}
  return bv&&{p:bv,snap:kind,edge:ed,face:undefined,surf:bv}}
 let p=h.point.clone(),snap='plocha',edge=null,best=10;
 const near=8*(cam.right-cam.left)/cam.zoom/view.clientWidth*3;
 for(const e of fedges){if(e.a.distanceTo(h.point)>near&&e.b.distanceTo(h.point)>near&&new THREE.Line3(e.a,e.b).closestPointToPoint(h.point,true,V()).distanceTo(h.point)>near)continue;
  for(const q of [e.a,e.b]){const d=dist(q);if(d<best){best=d;p=q.clone();snap='vrchol';edge=e}}}
 if(snap==='plocha'){best=8;for(const e of fedges){const q=new THREE.Line3(e.a,e.b).closestPointToPoint(h.point,true,V());const d=dist(q);if(d<best){best=d;p=q;snap='hrana';edge=e}}}
 return{p,snap,edge,face:faceOf[h.faceIndex],surf:h.point}}
function pathHit(ev){const r=view.getBoundingClientRect(),mx=ev.clientX-r.left,my=ev.clientY-r.top;let best=7,res=null;if(!pathG.visible)return null;
 for(const m of moves){if(m.rapid&&!$('#showR').checked)continue;const [x1,y1]=px(m.a),[x2,y2]=px(m.b),dx=x2-x1,dy=y2-y1,t=Math.max(0,Math.min(1,((mx-x1)*dx+(my-y1)*dy)/(dx*dx+dy*dy||1))),d=Math.hypot(x1+t*dx-mx,y1+t*dy-my);if(d<best){best=d;res={p:m.a.clone().lerp(m.b,t),line:m.line,text:m.text,snap:'dráha'}}}return res}
const info=p=>{const R=Math.hypot(p.y,p.z),A=((90-Math.atan2(p.z,p.y)*180/Math.PI)%360+360)%360;return`X ${f(p.x)}  Y ${f(p.y)}  Z ${f(p.z)}  |  od osy R ${f(R)}  (Ø ${f(2*R)})  A ${A.toFixed(1)}°`};
const xyz=p=>[p.x,p.y,p.z].map(v=>Math.round(v*1000)/1000);
function add(it){it.id=S.nid++;it.note=it.note||'';S.items.push(it);drawMarks();paint();renderList();store()}
let down=null,stroke=null;
renderer.domElement.addEventListener('pointerdown',e=>{down=[e.clientX,e.clientY,e.button];if(tool==='draw'&&e.button===0){const h=hit(e);stroke=h?[h.surf.clone()]:[]}});
renderer.domElement.addEventListener('pointermove',e=>{const h=hit(e)||null;$('#cursor').textContent=h?`${h.snap}: ${info(h.p)}`:'';tmpMark(h);if(stroke&&h){const l=stroke[stroke.length-1];if(!l||l.distanceTo(h.surf)>0.15){stroke.push(h.surf.clone());drawTmp(stroke)}}});
addEventListener('pointerup',e=>{if(stroke){if(stroke.length>1)add({kind:'draw',points:stroke.map(xyz)});stroke=null;tmpG.clear();return}
 if(!down||e.target!==renderer.domElement||e.button!==0||Math.hypot(e.clientX-down[0],e.clientY-down[1])>4)return;click(e)});
function click(e){if(tool==='view'||tool==='draw')return;let h=hit(e);if(tool==='note'){const g=pathHit(e);if(g)h=g;if(h)add({kind:g?'fix':'note',at:xyz(h.p),...(g?{gcodeFile:S.gname,line:g.line,gcode:g.text}:{})});return}
 if(!h){if(tool==='measure'||tool==='point'){const g=pathHit(e);if(g)h=g}if(!h)return}
 if(tool==='point')return add({kind:'point',at:xyz(h.p)});
 if(tool==='fforbid'||tool==='fpocket'){if(h.face===undefined)return;const kind=tool==='fforbid'?'forbid':'pocket';const i=S.items.findIndex(it=>it.face===h.face&&it.kind===kind);if(i>=0){S.items.splice(i,1);drawMarks();paint();renderList();store();return}
  const b=new THREE.Box3(),p=geo.attributes.position;for(const t of faces[h.face])for(let j=0;j<3;j++)b.expandByPoint(V().fromBufferAttribute(p,3*t+j));
  return add({kind,face:h.face,faceFrom:S.raw.fr?'STEP':'STL',faceMin:xyz(b.min),faceMax:xyz(b.max),sample:xyz(h.surf),triangles:faces[h.face].length})}
 if(tool==='dia'&&!pend.length&&h.edge){const c=edgeCircle(h.edge);if(c)return add({kind:'dia',center:xyz(c.c),diameter:Math.round(2000*c.r)/1000,axis:xyz(c.n),points:[xyz(h.p)]})}
 pend.push(h.p);drawTmp(pend);
 if(tool==='measure'&&pend.length===2){const [a,b]=pend;add({kind:'measure',from:xyz(a),to:xyz(b),distance:Math.round(a.distanceTo(b)*1000)/1000,delta:xyz(b.clone().sub(a))});pend=[];tmpG.clear()}
 if(tool==='dia'&&pend.length===3){const c=circleFrom3(...pend);if(c)add({kind:'dia',center:xyz(c.c),diameter:Math.round(2000*c.r)/1000,axis:xyz(c.n),points:pend.map(xyz)});pend=[];tmpG.clear()}
 if(tool==='clamp'&&pend.length===2){const x=[pend[0].x,pend[1].x].sort((a,b)=>a-b),r=Math.max(...pend.map(p=>Math.hypot(p.y,p.z)));add({kind:'clamp',x0:+f(x[0]),x1:+f(x[1]),diameter:+f(2*r),holder:'sklíčidlo'});pend=[];tmpG.clear()}
 if(tool==='forbid'&&pend.length===2){const b=new THREE.Box3().setFromPoints(pend);add({kind:'forbid',min:xyz(b.min),max:xyz(b.max)});pend=[];tmpG.clear()}}
const dot=(p,color)=>{const m=new THREE.Points(new THREE.BufferGeometry().setFromPoints([p]),new THREE.PointsMaterial({color,size:8,sizeAttenuation:false,depthTest:false}));m.renderOrder=9;return m};
const line=(pts,color,onTop=true)=>{const l=new THREE.Line(new THREE.BufferGeometry().setFromPoints(pts),new THREE.LineBasicMaterial({color,depthTest:!onTop}));l.renderOrder=8;return l};
let hover=null;function tmpMark(h){if(hover){scene.remove(hover);hover=null}if(h&&tool!=='view'){hover=dot(h.p,h.snap==='vrchol'?0x00ff80:h.snap==='hrana'?0xffd000:0xffffff);scene.add(hover)}}
function drawTmp(pts){tmpG.clear();tmpG.add(line(pts,0xffff00));for(const p of pts.length<8?pts:[])tmpG.add(dot(p,0xffff00))}
const labels=[];
function drawMarks(){marksG.clear();labels.length=0;const L=$('#labels');L.innerHTML='';
 const label=(p,text)=>{const d=document.createElement('div');d.textContent=text;L.append(d);labels.push([p,d])},vv=a=>V(...a);
 for(const it of S.items){const c=KINDS[it.kind][1],t='#'+it.id+' ';
  if(it.at){marksG.add(dot(vv(it.at),c));label(vv(it.at),t+(it.line?'řádek '+it.line:''))}
  if(it.kind==='measure'){marksG.add(line([vv(it.from),vv(it.to)],c),dot(vv(it.from),c),dot(vv(it.to),c));label(vv(it.from).lerp(vv(it.to),0.5),t+f(it.distance)+' mm')}
  if(it.kind==='dia'){const n=vv(it.axis).normalize(),u=V(1,0,0).cross(n);if(u.length()<0.1)u.copy(V(0,1,0).cross(n));u.normalize();const w=n.clone().cross(u),ctr=vv(it.center);marksG.add(line([...Array(65)].map((_,i)=>ctr.clone().addScaledVector(u,Math.cos(i/32*Math.PI)*it.diameter/2).addScaledVector(w,Math.sin(i/32*Math.PI)*it.diameter/2)),c),dot(ctr,c));label(ctr,t+'Ø '+f(it.diameter))}
  if(it.kind==='draw'){const P=it.points.map(vv);marksG.add(line(P,c,false),line(P,c));label(P[0],t)}
  if(it.kind==='clamp'){const len=Math.max(it.x1-it.x0,0.05),g=new THREE.CylinderGeometry(it.diameter/2+0.15,it.diameter/2+0.15,len,64,1,true);g.rotateZ(Math.PI/2);const m=new THREE.Mesh(g,new THREE.MeshBasicMaterial({color:c,transparent:true,opacity:0.38,side:THREE.DoubleSide,depthWrite:false}));m.position.x=(it.x0+it.x1)/2;marksG.add(m);label(V((it.x0+it.x1)/2,0,it.diameter/2),t+it.holder)}
  if(it.min){const s=vv(it.max).sub(vv(it.min)),g=new THREE.BoxGeometry(Math.max(s.x,.05),Math.max(s.y,.05),Math.max(s.z,.05)),ctr=vv(it.min).addScaledVector(s,.5);const m=new THREE.Mesh(g,new THREE.MeshBasicMaterial({color:c,transparent:true,opacity:0.3,depthWrite:false}));m.position.copy(ctr);const e=new THREE.LineSegments(new THREE.EdgesGeometry(g),new THREE.LineBasicMaterial({color:c}));e.position.copy(ctr);marksG.add(m,e);label(ctr,t+'zóna')}
  if(it.face!==undefined)label(vv(it.sample),t+(it.kind==='pocket'?'kapsa':'zakázáno'))}}
function paint(){if(!geo)return;const c=geo.attributes.color;c.array.fill(0.65);for(const it of S.items)if(it.face!==undefined&&faces[it.face]){const col=new THREE.Color(KINDS[it.kind][1]);for(const t of faces[it.face])for(let j=0;j<3;j++)c.setXYZ(3*t+j,col.r,col.g,col.b)}c.needsUpdate=true}
function renderList(){const L=$('#list');L.innerHTML='';for(const it of S.items){const d=document.createElement('div');d.className='item';
 let t=`#${it.id} ${KINDS[it.kind][0]}`,body='';
 if(it.at)body=info(V(...it.at))+(it.line?`<br>řádek ${it.line}: <code>${it.gcode.replace(/</g,'&lt;')}</code>`:'');
 if(it.kind==='measure')body=`<b>${f(it.distance)} mm</b><br>ΔX ${f(it.delta[0])}  ΔY ${f(it.delta[1])}  ΔZ ${f(it.delta[2])}`;
 if(it.kind==='dia')body=`<b>Ø ${f(it.diameter)} mm</b><br>střed ${info(V(...it.center))}`;
 if(it.face!==undefined)body=`plocha modelu: X ${f(it.faceMin[0])} až ${f(it.faceMax[0])}`;
 d.innerHTML=`<button class="x">✕</button><b style="color:#${KINDS[it.kind][1].toString(16).padStart(6,'0')}">${t}</b><div>${body}</div>`;
 const num=(label,get,set)=>{const s=document.createElement('label');s.textContent=label+' ';const i=document.createElement('input');i.type='number';i.step='0.01';i.value=get();i.onchange=()=>{set(parseFloat(i.value)||0);drawMarks();store()};s.append(i);return s};
 if(it.kind==='clamp'){const r=document.createElement('div');r.className='num';r.append(num('X od',()=>it.x0,v=>it.x0=v),num('X do',()=>it.x1,v=>it.x1=v),num('Ø',()=>it.diameter,v=>it.diameter=v));const s=document.createElement('select');for(const o of ['sklíčidlo','čelisti svěráku','kleština','jiné'])s.add(new Option(o,o,false,o===it.holder));s.onchange=()=>{it.holder=s.value;drawMarks();store()};r.append(s);d.append(r)}
 if(it.min)for(const [k,n] of [['min','od'],['max','do']]){const r=document.createElement('div');r.className='num';r.append(n,...[0,1,2].map(j=>num('XYZ'[j],()=>it[k][j],v=>it[k][j]=v)));d.append(r)}
 const ta=document.createElement('textarea');ta.placeholder='poznámka pro Claude…';ta.value=it.note;ta.oninput=()=>{it.note=ta.value;store()};d.append(ta);
 d.querySelector('.x').onclick=()=>{S.items.splice(S.items.indexOf(it),1);drawMarks();paint();renderList();store()};L.append(d)}}
/* ---------- G-kod ---------- */
function parseG(text){const L=text.split(/\r?\n/),out=[];let x=0,y=0,z=50,a=0,mode=0,seen=false;const rot=(x,y,z,a)=>{const t=-a*Math.PI/180,c=Math.cos(t),s=Math.sin(t);return V(x,c*y-s*z,s*y+c*z)};
 L.forEach((raw,i)=>{const l=raw.replace(/\(.*?\)/g,'').split(';')[0].toUpperCase();const w=[...l.matchAll(/([A-Z])\s*(-?\d*\.?\d+)/g)].map(m=>[m[1],parseFloat(m[2])]);if(!w.length)return;const gs=w.filter(p=>p[0]==='G').map(p=>p[1]);
  if(gs.some(g=>[53,28,92,92.4,10,4].includes(g))){if(gs.includes(92.4))a=0;return}for(const g of gs)if([0,1,2,3].includes(g))mode=g;
  const d=Object.fromEntries(w);if(!['X','Y','Z','A'].some(k=>k in d))return;const nx=d.X??x,ny=d.Y??y,nz=d.Z??z,na=d.A??a;let pts=[];
  if(mode>=2){const cx=x+(d.I||0),cy=y+(d.J||0),r=Math.hypot(x-cx,y-cy);let t0=Math.atan2(y-cy,x-cx),t1=Math.atan2(ny-cy,nx-cx),da=t1-t0;if(mode===3&&da<=1e-6)da+=2*Math.PI;if(mode===2&&da>=-1e-6)da-=2*Math.PI;
   const n=Math.max(8,Math.ceil(Math.abs(da)/0.2));for(let k=1;k<=n;k++){const u=k/n;pts.push(rot(cx+r*Math.cos(t0+da*u),cy+r*Math.sin(t0+da*u),z+(nz-z)*u,na))}}
  else{const n=Math.max(1,Math.ceil(Math.abs(na-a)/4));for(let k=1;k<=n;k++){const u=k/n;pts.push(rot(x+(nx-x)*u,y+(ny-y)*u,z+(nz-z)*u,a+(na-a)*u))}}
  let prev=rot(x,y,z,a);for(const p of pts){if(seen)out.push({a:prev,b:p,rapid:mode===0,line:i+1,text:raw.trim()});prev=p}x=nx;y=ny;z=nz;a=na;seen=true});return out}
function drawPath(){pathG.clear();for(const [rapid,color] of [[false,0x35a7ff],[true,0xff7050]]){if(rapid&&!$('#showR').checked)continue;const P=moves.filter(m=>m.rapid===rapid).flatMap(m=>[m.a,m.b]);if(P.length)pathG.add(new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(P),new THREE.LineBasicMaterial({color,clippingPlanes:[clip]})))}pathG.visible=$('#showG').checked}
$('#showG').onchange=drawPath;$('#showR').onchange=drawPath;
/* ---------- soubory ---------- */
const data=()=>({format:'zakresleni-1',model:S.name,gcode:S.gname,saved:new Date().toISOString(),coords:'mm; X podel osy A (X0 = volny konec), Y0 Z0 = osa A, A0; model = rotace*STEP + posun',rotation:S.rot.elements.map(v=>Math.round(v)),offset:S.off,items:S.items});
const key=()=>'zakresleni:'+S.name;function store(){try{localStorage.setItem(key(),JSON.stringify(data()))}catch(e){}}
function applyMarks(j){if(j.format!=='zakresleni-1')throw new Error('Neznámý soubor značek');if(!S.raw)throw new Error('Nejdřív otevři model');S.rot.fromArray(j.rotation);S.off=j.offset;['ox','oy','oz'].forEach((k,i)=>$('#'+k).value=S.off[i]);S.items=j.items;S.nid=Math.max(0,...S.items.map(i=>i.id))+1;build();renderList()}
// model (trojúhelníky + čísla ploch) pro modul kapsování, jen když je označená kapsa
const full=()=>{const d=data();if(S.items.some(i=>i.kind==='pocket'))d.mesh={positions:Array.from(geo.attributes.position.array,v=>Math.round(v*1e5)/1e5),faces:Array.from(faceOf)};return d};
$('#save').onclick=()=>{const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([JSON.stringify(full())],{type:'application/json'}));a.download=(S.name.replace(/\.\w+$/,'')||'dil')+'_znacky.json';a.click()};
async function open(files){const order=f=>/\.(stl|step|stp)$/i.test(f.name)?0:/\.json$/i.test(f.name)?2:1;
 for(const file of [...files].sort((a,b)=>order(a)-order(b))){try{if(order(file)===0){await loadModel(file.name,await file.arrayBuffer());let old=null;try{old=localStorage.getItem(key())}catch(e){}if(old&&JSON.parse(old).items.length&&confirm('Obnovit rozpracované značky k tomuto modelu?'))applyMarks(JSON.parse(old))}
  else if(order(file)===2)applyMarks(JSON.parse(await file.text()));else{S.gname=file.name;moves=parseG(await file.text());drawPath()}
  $('#info').textContent=`Model: ${S.name||'–'}   G-kód: ${S.gname||'–'}`}catch(e){$('#info').textContent='Chyba: '+e.message;console.error(e)}}}
$('#file').onchange=e=>{open(e.target.files);e.target.value=''};
addEventListener('dragover',e=>e.preventDefault());addEventListener('drop',e=>{e.preventDefault();open(e.dataTransfer.files)});
document.querySelectorAll('[data-rot]').forEach(b=>b.onclick=()=>{if(!S.raw)return;if(S.items.length&&!confirm('Otočením dílu se smažou značky. Pokračovat?'))return;const m=new THREE.Matrix4()['makeRotation'+b.dataset.rot.toUpperCase()](Math.PI/2);S.rot.premultiply(m);S.items=[];autoOffset();build();renderList();fit()});
['ox','oy','oz'].forEach((k,i)=>$('#'+k).onchange=e=>{if(!S.raw)return;S.off[i]=parseFloat(e.target.value)||0;build();store()});
function cutUpdate(){const ax=$('#cutAx').value;if(!ax||!mesh){clip.set(V(-1,0,0),1e9);$('#cutVal').textContent='';return}const b=new THREE.Box3().setFromObject(mesh),k=ax.toLowerCase(),v=b.min[k]+(b.max[k]-b.min[k])*$('#cut').value/1000;clip.set(V(ax==='X'?-1:0,ax==='Y'?1:0,ax==='Z'?-1:0),ax==='Y'?-v:v);$('#cutVal').textContent=`${ax} = ${f(v)}`}
$('#cutAx').onchange=cutUpdate;$('#cut').oninput=cutUpdate;
addEventListener('resize',resize);addEventListener('keydown',e=>{if(e.key==='Escape'){pend=[];tmpG.clear()}});
setTool('view');resize();fit(V(0,-1,0));
renderer.setAnimationLoop(()=>{controls.update();renderer.render(scene,cam);for(const [p,d] of labels){const [x,y]=px(p);d.style.left=x+'px';d.style.top=y+'px'}});
window.__app={S,open,fit,setTool,px,get moves(){return moves},get fedges(){return fedges},edgeCircle,add};
