# Makes web/ships/list.js: python3 make_ship_list.py vehicles.json ../web/ships/list.js
# (vehicles.json = https://api.uexcorp.uk/2.0/vehicles). New ships need a group in T below.
import json, sys
d=json.load(open(sys.argv[1]))['data']
# sizes UEX has no figures for (length, width, height)
OV={'Aegis Retaliator':(71,53,12.5),'Aegis Retaliator Bomber':(71,53,12.5),'Aegis Javelin':(480,198,72),'Anvil Hawk':(17,22,6.5),'Anvil Hurricane':(22,18.2,6),'Aopoa Khartu-al':(32,13.5,8.75),"Aopoa San'tok.yāi":(24,9,18),'Crusader Mercury Star Runner':(56,51,16),'Crusader Genesis Starliner':(85,90,16),'Tumbril Nova Tank':(16,7,5),'Argo CSV-FM':(5.44,4.13,2.81),'Drake MULE':(4.2,3,2.7),'Gatac Syulen':(20,22,15),'Argo MPUV Cargo':(9.5,8.5,4.3),'Argo MPUV Personnel':(9.5,8.5,4.3),'Anvil C8R Pisces Rescue':(13,10,3.25),'Anvil Auxilia':(17,7,5.5),'MISC Starlancer BLD':(83,52,16),'Kruger L-22 Alpha Wolf':(21.5,10.5,4.2),'Origin G12-A':(7.25,5.8,2.7),'Origin G12-R':(7.25,5.8,2.7),'RSI Ursa Medivac':(8.75,6,3.5),'Anvil C8 Pisces':(13,10,3.25),'Anvil C8X Pisces Expedition':(13,10,3.25),'Aegis Reclaimer':(155,118,50),'Banu Merchantman':(237,203,80),'MISC Hull C':(125,60,26.3),
 'Aegis Gladius Pirate':(21,17.5,5.5),'Aegis Hammerhead Best In Show Edition':(120,72,16),'Aegis Reclaimer Best In Show Edition':(155,118,50),'Anvil Ballista Dunestalker':(17,7,5.5),'Anvil Ballista Snowblind':(17,7,5.5),'Argo MOLE Carbon Edition':(45,26,15),'Argo MOLE Talus Edition':(45,26,15),'Drake Caterpillar Best In Show Edition':(111.5,39.5,13.4),'Drake Cutlass Black Best In Show Edition':(37.5,26.5,11.5),'Origin 600i Executive Edition':(91.5,52,17)}
for k in('A2','C2','M2'): OV[f'Crusader {k} Hercules Starlifter']=(94,70,23)
for k in('Ion','Inferno'): OV[f'Crusader Ares Star Fighter {k}']=(27,30,6)
T={
'snub':'Merlin,Archimedes,Fury,Fury MX,Fury LX,85X,Skylark,Pitbull',
'mediumfighter':'Sabre,Hornet,Super Hornet,Mantis,Meteor',
'heavyfighter':'Vanguard,F8C,Hurricane,Ares,Scorpius,Guardian,Prowler,Glaive,Scythe',
'gunship':'Redeemer,Constellation,Paladin,Valkyrie,Valkyrie Liberator Edition,Starlancer TAC,Cutlass Steel,Legionnaire',
'bomber':'Retaliator,Eclipse,Gladiator,A1 Spirit,A2 Hercules',
'subcapital':'Hammerhead,Perseus,Nautilus,Tiburon,Polaris',
'capital':'Idris,Javelin,Kraken,Odin',
'salvager':'Reclaimer,Vulture,MOTH,Fortune,Salvation',
'miner':'MOLE,Prospector,Golem,Arrastra,Orion',
'explorer':'Carrack,Odyssey,Endeavor,Terrapin,600i Explorer,Corsair,Aquila,Clipper,Freelancer DUR,E1 Spirit,Zeus Mk II ES,Reliant Sen',
'liner':'890,600i,Genesis,Phoenix,400i',
'hauler':'Hull B,Hull C,Hull D,Hull E,Hull A,Ironclad,Liberator',
'tanker':'Starfarer,Vulcan,Crucible,Expanse,Pioneer,Starlite,SRV,Starlancer BLD,Galaxy',
'freighter':'Caterpillar,Hercules,C1 Spirit,Freelancer,Cutlass,RAFT,Hermes,Taurus,Starlancer MAX,Zeus,Mercury,Merchantman,Asgard,Apollo,Shiv,Nomad,Railen',
'racer':'Razor,M50,350r,Mustang Gamma,Mustang Omega,M60',
'sail':"Khartu,San'tok,Tyilui,Railen,Hyūn,Syulen,Defender",
'bike':'Nox,Dragonfly,HoverQuad,X1,Pulse',
'suit':'ATLS',
'tank':'Nova,Ballista,Centurion,Spartan,Storm,MTC,MDC',
'rover':'Cyclone,Ursa,Lynx,ROC,STV,PTV,UTV,MULE,CSV,G12,Ranger,Auxilia',
'shuttle':'Pisces,MPUV,Aurora,Mustang,100i,125a,135c,300i,315p,325a,Avenger,Cutter,Intrepid,Reliant,Herald,Basher,M80,Terrapin',
'fighter':'Gladius,Arrow,Hawk,Buccaneer,Blade,Talon,Stinger,Wolf,Stingray,Marauder'}
import re,collections
flat=[(k,h) for h,l in T.items() for k in l.split(',')]
out=[];miss=[]
seen=set()
for v in sorted(d,key=lambda v:v['name_full'].lower()):
    if v['is_addon']: continue
    n=v['name_full'].replace('Star Fighter ','').strip()
    if n in seen: continue
    seen.add(n)
    c=[(len(k),h) for k,h in flat if re.search(r'(^|[ -])'+re.escape(k)+r'(?![a-z0-9])',n)]
    if not c: miss.append(n); continue
    h=max(c)[1]
    # variants with a different job
    if 'Hornet' in n: h='mediumfighter'
    s=OV.get(v['name_full']) or tuple(float(v[k] or 0) for k in('length','width','height'))
    if not all(s): miss.append(n+' NOSIZE'); continue
    s=[int(x) if x==int(x) else round(x,2) for x in s]
    out.append((n,h,*s,1 if v['is_concept'] else 0))
print(len(out),'missing',miss)
print({h:[o[0] for o in out if o[1]==h] for h in T})
with open(sys.argv[2],'w') as f:
    f.write('// Every ship and vehicle the app knows: name, our design for its type, length, width, height in metres,\n// and 1 when it is not in the game yet. Sizes: UEX (uexcorp.space), gaps filled from starcitizen.tools, Dec 2026.\nexport const SHIPS = [\n'+''.join('  '+json.dumps(o,ensure_ascii=False)[0:]+',\n' for o in map(list,out))+'];\n')
