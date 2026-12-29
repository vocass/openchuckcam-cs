"""Hrubování 4. osou tahy podél X s pootáčením po 15° (fréza 6). Vstup: model ze značek (JSON) a p4_orig.nc z OpenChuckCAM
(hlavička a dokončení se převezmou). Cesty jsou zatím napevno pro díl ventil."""
import json,math,numpy as np,re
P=np.array(json.load(open('/tmp/v/app_znacky.json'))['mesh']['positions']).reshape(-1,3,3)
# husté body na povrchu
rng=np.random.default_rng(1)
a,b,c=P[:,0],P[:,1],P[:,2]
area=np.linalg.norm(np.cross(b-a,c-a),axis=1)/2
n=np.ceil(area/0.015).astype(int)
idx=np.repeat(np.arange(len(P)),n);r1=np.sqrt(rng.random(len(idx)));r2=rng.random(len(idx))
S=(1-r1)[:,None]*a[idx]+(r1*(1-r2))[:,None]*b[idx]+(r1*r2)[:,None]*c[idx]
S=np.vstack([S,P.reshape(-1,3)])
R,AL,AP,DA,RS=3.0,0.2,0.6,15,12.5
XMIN,XSTART,DX=-39.1,4.0,0.2
FEED,PLUNGE,TAN=600,200,math.tan(math.radians(10))
xs=np.arange(XSTART,XMIN-1e-9,-DX)          # od volneho konce ke sklicidlu
def envelope(A):
    t=math.radians(A);y=S[:,1]*math.cos(t)-S[:,2]*math.sin(t);z=S[:,1]*math.sin(t)+S[:,2]*math.cos(t)
    m=(np.abs(y)<R+AL)&(z>2);x,y,z=S[m,0],y[m],z[m]
    half=np.sqrt((R+AL)**2-y*y)
    lo=np.clip(np.ceil((XSTART-(x+half))/DX),0,len(xs)).astype(int);hi=np.clip(np.floor((XSTART-(x-half))/DX),-1,len(xs)-1).astype(int)
    env=np.zeros(len(xs))
    for k in range(int((hi-lo).max())+1):
        ok=lo+k<=hi
        np.maximum.at(env,(lo+k)[ok],z[ok]+AL)
    env[env<2.5]=env[env>=2.5].min()
    return env
def limit(prof):                              # sjezd nejvýš pod úhlem 10°
    out=prof.copy()
    for i in range(1,len(out)): out[i]=max(out[i],out[i-1]-TAN*DX)
    return out
def simplify(pts):
    out=[pts[0]]
    for i in range(1,len(pts)-1):
        (x0,z0),(x1,z1),(x2,z2)=out[-1],pts[i],pts[i+1]
        zi=z0+(z2-z0)*(x1-x0)/(x2-x0) if x2!=x0 else z1
        if not(-0.0005<=zi-z1<=0.01): out.append(pts[i])
    out.append(pts[-1]);return out
lines=[];secs=0.0
def emit(l): lines.append(l)
def move(p,q,f): 
    global secs; secs+=math.dist(p,q)/f*60
emit('M5');emit('T1 M6');emit('M7');emit('S12000 M3');emit('G0 Z45.000')
for k in range(360//DA):
    A=k*DA;env=envelope(A);rem=np.full(len(xs),RS)
    if np.min(env)>RS-0.02: continue
    emit(f'; uhel A{A}');emit('G0 Z16.000' if k else 'G0 Z45.000');emit(f'G0 A{A:.3f}');emit(f'G0 X{XSTART:.3f} Y0.000');emit('G0 Z14.000')
    level=RS
    while True:
        level=round(level-AP,4)
        want=np.maximum(env,level)
        if not np.any(want<rem-0.02) or level<env.min()-AP: break
        last=np.nonzero(want<rem-0.02)[0].max()
        # tam (ke sklíčidlu): sjezd pod úhlem jen tam, kde je materiál; nad obrobeným volně
        f=want[:last+1].copy()
        for i in range(1,len(f)): f[i]=max(want[i],min(rem[i],f[i-1]-TAN*DX))
        prev=(XSTART,float(f[0]))
        emit(f'G1 Z{prev[1]:.3f} F{PLUNGE}')
        for x,z in simplify(list(zip(xs[:last+1],f)))[1:]:
            emit(f'G1 X{x:.3f} Z{z:.3f} F{FEED}');move(prev,(x,z),FEED);prev=(x,z)
        rem[:last+1]=np.minimum(rem[:last+1],f)
        back=f.copy()
        for i in range(len(back)-2,-1,-1): back[i]=max(want[i],min(rem[i],back[i+1]-TAN*DX))
        for x,z in simplify(list(zip(xs[:last+1][::-1],back[::-1])))[1:]:
            emit(f'G1 X{x:.3f} Z{z:.3f} F{FEED}');move(prev,(x,z),FEED);prev=(x,z)
        rem[:last+1]=np.minimum(rem[:last+1],back)
emit('G0 Z45.000');emit('G0 A360.000');emit('G92.4 A0 S0');emit('M9')
src=open('/tmp/v/an/p4_orig.nc').read().split('\n')
s1=next(i for i,l in enumerate(src) if l.startswith(';@MKR|TOOLPATH_START|toolpath_number=1'))
s2=next(i for i,l in enumerate(src) if l.startswith(';@MKR|TOOLPATH_START|toolpath_number=2'))
head=[l.replace('; Program z OpenChuckCAM; na stroji neodzkouseno.','; Hrubovani: tahy podel X, A stoji, po 15 st. Dokonceni z OpenChuckCAM. Na stroji neodzkouseno.') for l in src[:s1]]
out=head+[src[s1]]+lines+src[s2:]
open('new4.nc','w',newline='\r\n').write('\n'.join(out))
print('hrubovani radku',len(lines),'cas min',round(secs/60,1),'nejmensi Z',min(float(m) for l in lines for m in re.findall(r'^G1.*Z(-?[\d.]+)',l)))
