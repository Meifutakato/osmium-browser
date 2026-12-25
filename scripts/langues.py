#!/usr/bin/env python3
# Osmium Browser — vérifie les traductions de l'interface (le texte français sert de clé).
import re,glob,json
def rust_str(src,i):
    # src[i]=='"'
    j=i+1; out=''
    while True:
        c=src[j]
        if c=='\\':
            n=src[j+1]
            if n=='n': out+='\n'; j+=2
            elif n=='"': out+='"'; j+=2
            elif n=='\\': out+='\\'; j+=2
            elif n=='\n':
                j+=2
                while src[j] in ' \t\n': j+=1
            elif n=='u':
                k=src.index('}',j); out+=chr(int(src[j+3:k],16)); j=k+1
            else: out+=n; j+=2
        elif c=='"': return out,j+1
        else: out+=c; j+=1
cles=[]
for f in [x for x in sorted(glob.glob('src/*.rs')) if not x.endswith('langue.rs')]:
    s=open(f).read()
    for m in re.finditer(r'\btrf?\(\s*"',s):
        k,_=rust_str(s,m.end()-1); cles.append(k)
    if f.endswith('erreur.rs'):
        for m in re.finditer(r'\(\s*"[A-Za-z0-9]+",\s*"',s):
            k,_=rust_str(s,m.end()-1); cles.append(k)
for k in ["Qwant (France)","Ecosia (Allemagne)","Startpage (Pays-Bas)","Brave Search","Google","DuckDuckGo"]:
    cles.append(k)
seen=[];[seen.append(k) for k in cles if k not in seen]



# Phrases de l'interface pas encore traduites, langue par langue.
# Usage : python3 scripts/langues.py   (depuis la racine du dépôt)
import os
marques = {"Brave Search", "Google", "DuckDuckGo"}
manque_total = 0
for fichier in sorted(os.listdir("langues")):
    table = json.load(open(os.path.join("langues", fichier)))
    manque = [k for k in seen if k not in table and k not in marques]
    manque_total += len(manque)
    print(f"{fichier[:-5]} : {len(table)} phrases, {len(manque)} à traduire")
    for k in manque:
        print("   ", repr(k))
sys_exit = 1 if manque_total else 0
raise SystemExit(sys_exit)
