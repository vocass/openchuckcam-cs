# Kapsování a zakreslovací stránka – použití, oprava, obnova od nuly

## 1. Z čeho se to skládá
| Část | Kde v repozitáři | Co dělá |
|---|---|---|
| zakreslovací stránka | `zakreslovani/` | jeden soubor HTML bez internetu: model, značky, měření |
| modul kapsování | `kapsy/` | samostatný program v Rustu: značky → G-kód |
| dvě položky v menu File | `overlay/kapsy_menu.rs` + `tools/apply.py` | jen spouští dva soubory ležící vedle programu |
| sestavení | `.github/workflows/czech.yml` | denně + po každém push; vydá `OpenChuckCAM-cestina.zip` |

„Kontejner“: kapsy.exe a Zakreslovani.html na OpenChuckCAM nezávisí (žádný společný kód ani formát).
Do nové verze se přenesou samy. Jediná vazba jsou dvě tlačítka; když se v nové verzi změní menu File,
sestavení projde dál bez nich (v logu `Pocket menu not added`) a oba soubory jdou spustit dvojklikem.

## 2. Použití
1. V programu: File → **Kapsy: zakreslit na model…** (nebo dvojklik na Zakreslovani.html).
2. Otevřít STEP/STL. Nástrojem pro kapsu kliknout na **dno** kapsy. Zakreslit upnutí a zakázané zóny.
3. **Uložit značky** → `<díl>_znacky.json` ve Stažených souborech (s modelem uvnitř, klidně 10 MB).
4. File → **Kapsy: vytvořit G-kód** (vezme nejnovější `*_znacky.json` ze Stažených) nebo soubor přetáhnout na kapsy.exe.
5. Výsledek vedle souboru značek: `<díl>_kapsy.nc`, `<díl>_nastroj.json`, `<soubor>.log.txt`.
6. Jiný nástroj nebo podmínky: upravit `<díl>_nastroj.json` a spustit znovu.
7. Před frézováním zkontrolovat dráhu v ovladači a první chod udělat naprázdno nad dílem.

Uložený soubor z dřívější verze stránky model neobsahuje → otevřít model, načíst značky, uložit znovu.

### Nástroj (`_nastroj.json`), výchozí = plochá 2 mm, hliník 6061
tool_diameter 2, flute_length 8, tool_number 3, rpm 12000, feed 500, plunge 200, step_down 0.15,
stepover 1.0 (nejvýš polovina průměru), helix_diameter 1.2, ramp_angle 3, safe_z 15.

### Souřadnice G-kódu
- Nástroj jde kolmo na vybrané dno (rovina kolmá na osu ±X, ±Y, ±Z modelu ve stránce).
- X0 Y0 = střed obálky dílu, Z0 = nejvyšší bod dílu v tomto směru.
- Které směry modelu jsou osy X a Y stroje, vypíše program na řádku „Ustavení na stroji“ – podle toho díl upnout.
- Všechny kapsy v jednom souboru musí mít stejný směr; každá se udělá celá, pak další.
- Osa A se neprogramuje (ruční / indexované upnutí).

## 3. Kontroly v modulu (když neprojde, G-kód se neuloží)
- zaříznutí do modelu > 0,03 mm (nástroj jako válec, proti trojúhelníkům modelu),
- zásah do upnutí (válec X od–do, Ø) nebo zakázaného kvádru (nástroj 20 mm nad špičkou),
- kapsa hlubší než břit.
Nekontroluje se: zakázané PLOCHY, tvar držáku/vřetena, přejezdy mezi upnutím a prvním najetím
(jdou ve výšce safe_z), textové poznámky a „tady se mi to nelíbí“ (ty čte jen Claude).

## 4. Formát souboru značek `zakresleni-1`
`{format, model, gcode, saved, coords, rotation: 16 čísel, offset: [x,y,z], items: [...], mesh?}`
- souřadnice: mm, X podél osy A (X0 = volný konec), Y0 Z0 = osa A
- `mesh` (jen když existuje kapsa): `positions` = 9 čísel na trojúhelník, `faces` = číslo plochy každého trojúhelníku
- položky: `clamp{x0,x1,diameter,holder}`, `forbid{min,max}` nebo `{face}`, `pocket{face,faceFrom,faceMin,faceMax,sample,triangles}`,
  `fix{at,gcodeFile,line,gcode}`, `note{at}`, `measure{from,to,distance,delta}`, `dia{center,diameter,axis}`,
  `point{at}`, `draw{points}`; každá má `id, kind, note`
- modul čte: `model`, `mesh`, `items[].{kind,face,note,min,max,x0,x1,diameter,circle,normal,top,depth}`
- ručně (zatím jen Claude, stránka to neumí): u položky `pocket` lze dát `top` a `depth` (mm pod nulou, mělčí než dno plochy),
  nebo místo `face` kruh `circle: [x, y, r]` (souřadnice G-kódu) s `normal` (směr čela v modelu) a `depth`

## 5. Zakreslovací stránka
Zdroj: `zakreslovani/ui.html` (vzhled, popisky), `app.js` (logika), `build.py` (složí jeden HTML), `package.json`
(three, occt-import-js, esbuild). Sestavení: `cd zakreslovani && npm install && python build.py ../Zakreslovani.html`.

Funkce:
- otevřít STL / STEP (odchylka 0,005, úhel 0,1) / G-kód / soubor značek; nejdelší osa se sama otočí do X,
  konec modelu X = 0, Y/Z na střed obálky; tlačítka otočení a pole posunu
- nástroje: pohled, bod, měření, průměr (kružnice z hrany, jinak ze 3 bodů), upnutí, zakázaný kvádr,
  zakázaná plocha, kapsa (plocha ze STEP, u STL souvislé trojúhelníky do 25°), kreslení, poznámka
- G-kód: otáčení A (bod se natočí o −A kolem X), oblouky G2/G3 I/J, G92.4 nuluje A
- řez, přichytávání na vrcholy a hrany, u bodu vypíše X Y Z R Ø A
- rozdělaná práce se ukládá v prohlížeči (localStorage); `window.__app` slouží pro automatické testy

Stavba `app.js`: import → `build()` (geometrie po rotaci a posunu) → `topology()` (vrcholy, hrany, `faceOf`)
→ `hit()` (výběr s přichytáváním) → `add()` (nová značka) → `data()`/`full()` (uložení), `applyMarks()` (načtení).

## 6. Modul `kapsy` (jak funguje)
1. Načte značky, z ploch `pocket` určí směr z normál (musí být rovné dno).
2. Otočí model tak, aby směr byl +Z, posune nulu na střed nahoře (`turn` / `unturn`).
3. Obrys dna = volné hrany plochy. Vnitřní smyčka se stěnou dolů je díra (přejede se), se stěnou nahoru ostrůvek.
   Body na kružnici (odchylka < 0,01) → přesný oblouk.
4. Knihovna **BREP_cam =0.31.0** (`generate_with_context`, `Strategy::Pocket2D`, vlastní `PlanarInput`):
   obvodové kapsování zevnitř ven, dokončení stěny, do hloubky po kapsách, šroubovicový sjezd;
   kde se nevejde, `no_plunge` nahradí kolmý sjezd šikmým (tam a zpět po následující dráze, úhel `ramp_angle`);
   zápichy do materiálu uživatel nechce.
5. Pohyby → G0/G1/G2/G3, posuv omezen na max(feed, plunge), hlavička Makera, konec M9/M05/G28/M02.
6. Kontroly (oddíl 3).

Licence BREP_cam: používat **beze změn** (úpravy knihovny licence žádá postoupit autorům).
Potřebné chování řešit v `kapsy/src/main.rs`. Náhrada, kdyby knihovna nestačila: `cavalier_contours`
(MIT/Apache, jen odsazování kontur – vrstvy a sjezdy by se psaly vlastní).

## 7. Oprava
| Příznak | Kde hledat |
|---|---|
| chybí položky v menu | log sestavení `Pocket menu not added` → v `tools/apply.py` upravit `anchor` podle `apps/openchuck-ui/src/shell/frame.rs` (menu File, před „Settings…“) |
| čeština se nesestaví po nové verzi | log Actions; `tools/apply.py`, `tools/missing.py`, `tools/GLOSSARY.md` |
| nesestaví se kapsy | verze je zamčená (`kapsy/Cargo.lock`); po aktualizaci Rustu `cargo update` jen pro ostatní balíky |
| „v souboru chybí model“ | uložit značky znovu z aktuální stránky |
| „dráha zařezává“ / „zasáhl do upnutí“ | zkontrolovat označenou plochu a rozměry zón; menší fréza |
| „břit frézy má jen…“ | jiný `flute_length`/nástroj, nebo kapsu z druhé strany |

Testy: `cd kapsy && cargo test --release`. Zkouška celku: ve stránce označit dno kapsy, uložit, spustit kapsy,
v logu zaříznutí 0.000.

## 8. Obnova od nuly
1. Repozitář: tento (`vocass/openchuckcam-cs`, veřejný). Když chybí: založit, vrátit soubory z kopie, povolit Actions.
2. Kdyby nebyly ani soubory: čeština = vyjmout texty z OpenChuckCAM a přeložit (`overlay/`, vložení přes upravené
   epaint/egui – viz `tools/apply.py` a poznámky projektu `claude/openchuckcam_poznatky.md`); stránka podle oddílů 4 a 5;
   modul podle oddílu 6; menu = dvě tlačítka spouštějící `explorer Zakreslovani.html` a `cmd /c start … kapsy.exe`;
   workflow: stáhnout nejnovější noční balík, sestavit, přibalit `openchuck-ui.exe`, `kapsy.exe`, `Zakreslovani.html`, vydat release.
3. Spustit Actions → „Czech build“ → Run workflow. Na PC spustit `Aktualizovat.bat`.

## 9. Stav ověření (29. 12. 2026)
Na Linuxu ověřeno na STEP ventilu: stránka → uložení → G-kód; zaříznutí 0.000 mm; upnutí a zóna správně zastaví uložení.
Neověřeno: simulace v ovladači, frézování na stroji.
