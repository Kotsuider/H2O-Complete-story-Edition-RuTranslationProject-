from pathlib import Path
import sys,subprocess,tempfile,zipfile,hashlib
root=Path(__file__).resolve().parent
sys.path.insert(0,str(root.parent))
from ethornell_py.disassembler import EthornellV0Disassembler
from ethornell_py.markdown_io import decode_cell,decode_translation_breaks
from ru_f_translate import apply_ru_f
import re,json
tool=Path(sys.argv[1]).resolve()
game=Path(sys.argv[4]).resolve() if len(sys.argv)>4 else root.parents[1]
def cells(line):
 return [decode_cell(s.strip(" \t")) for s in re.split(r'(?<!\\)\|',line)[1:-1]]
with zipfile.ZipFile(tool/'Translation.zip') as z:
 scr_edits=[cells(l) for l in z.read('scr_lines.md').decode('utf-8-sig').splitlines() if l.startswith('|')][2:]
 assert not any(n.startswith('scenarios/') for n in z.namelist())
 history=json.loads(z.read('metadata.json'))['history']
 history_names={k.split(':')[0] for k in history}
 assert len(history)==5
 edits={}
 for line in z.read('suffix_lines.md').decode('utf-8-sig').splitlines()[4:]:
  if not line.startswith('|'):continue
  key,col,s,t,_=cells(line)
  n,j=key.split(':')
  edits.setdefault(n,{})[int(j),col]=t
 tables={n:[cells(l) for l in z.read(f'tables/{n}.md').decode('utf-8-sig').splitlines() if l.startswith('|')] for n in set(edits)|history_names}
seen=set()
def normalized(data):
 # Compare all instructions and message bytes after resolving relocated addresses.
 vm=EthornellV0Disassembler(data)
 end=vm.disassemble()
 positions=[o for o,_ in vm.instructions]+[end]
 ids={offset:i for i,offset in enumerate(positions)}
 buf=bytearray(data)
 for off,target in vm.code_addresses:
  buf[off:off+4]=ids[target].to_bytes(4,'little')
 for m in vm.string_addresses:
  buf[m.operand_offset:m.operand_offset+4]=(m.text_offset-end).to_bytes(4,'little')
 return [buf[o:stop] if op!=0x110 else b'history' for (o,op),stop in zip(vm.instructions,positions[1:])],buf[end:]
def compare(path,old):
 if path.name in history_names:
  assert normalized(path.read_bytes())==normalized(old.read_bytes()),path
 else:assert path.read_bytes()==old.read_bytes(),path
def check(path,mode):
 data=path.read_bytes()
 vm=EthornellV0Disassembler(data)
 end=vm.disassemble()
 rules=[rule for key,rule in sorted(history.items()) if key.split(':')[0]==path.name]
 entries=[o for o,op in vm.instructions if op==0x110]
 assert len(entries)==len(rules)
 for o,rule in zip(entries,rules):
  who,text,_=data[o+2:].split(b'\0',2)
  assert who==apply_ru_f(rule['speaker']).encode('cp932') and len(who)<32
  assert 0<len(text)<256
  if 'rows' in rule:
   md=tables[path.name]
   parts=[]
   for i in rule['rows']:
    cols=['TL'] if mode&4 else ['TLE','Edit','TLC','TL']
    parts.append(next(md[i+1][md[0].index(c)] for c in cols if c in md[0] and md[i+1][md[0].index(c)] not in ('','.')))
   expected=' '.join(decode_translation_breaks(v).strip() for v in parts)
   if mode&2:expected=expected.replace('Сэцуна-тан','Сэцуна').replace('Сэцуна-тян','Сэцуна')
  else:expected=rule['english' if mode&4 else 'japanese']
  assert text.rstrip()==apply_ru_f(expected).encode('cp932'),(path,mode,text,expected)
 sites={k for k,_ in vm.instructions}|{end}
 assert all(j in sites for _,j in vm.code_addresses),path
 for a in vm.string_addresses:
  assert end<=a.text_offset<len(data) and data.find(b'\0',a.text_offset)>=0,path
 for key,_,target in scr_edits:
  if key.split(':')[0]!=path.name:continue
  texts=[data[a.text_offset:data.index(0,a.text_offset)] for a in vm.string_addresses]
  hits=[v for v in texts if v.decode('cp932').replace('\r\n',' ')==apply_ru_f(target)]
  assert len(hits)==int(mode in (4,6)),(key,mode)
  if hits:
   assert len(hits[0])<=255
   print('SCR',key,'mode',mode,'bytes',len(hits[0]))
 if mode in (3,7) and path.name in edits:
  rows=tables[path.name]
  for (i,col),target in edits[path.name].items():
   source=next(c for c in (['TL'] if mode==7 else ['TLE','Edit','TLC','TL']) if c in rows[0] and rows[i+1][rows[0].index(c)] not in ('','.'))
   if source!=col:continue
   a=vm.string_addresses[i-1].text_offset
   actual=data[a:data.index(0,a)].decode('cp932')
   norm=lambda s:''.join(s.split())
   assert norm(actual)==norm(apply_ru_f(decode_translation_breaks(target))),(path.name,i,col)
   seen.add((path.name,i,col))
 return len(vm.string_addresses)

with tempfile.TemporaryDirectory(dir=tool.parent) as work:
 reference=Path(sys.argv[2]).resolve() if len(sys.argv)>2 else Path(work)/'reference'
 if len(sys.argv)==2:
  f=root.parent
  subprocess.run([sys.executable,f/'ethornell_tool.py','insertlocal',f/'h2o_der',tool.parent/'tables',reference,Path(work)/'sjis_ext.bin','--wrapper','monospace','--line-width','50','--scr',f/'scr.txt','--page-breaks',f/'page_breaks.txt'],cwd=work,check=True)
  subprocess.run([sys.executable,f/'choices_tool.py','insert',reference,reference,f/'choices.md'],cwd=work,check=True)
 outputs=[]
 for i in range(8):
  dst=Path(work)/str(i)
  args=[tool/'H2ORebuilder.exe','build','--game',game,'--archive',tool/'Translation.zip','--output',dst]
  if i&1:args+=['--no-scr']
  if i&2:args+=['--no-suffixes']
  if i&4:args+=['--translation','english']
  result=subprocess.run(args,check=True,stderr=subprocess.PIPE)
  assert b'keeping separate clicks' not in result.stderr,result.stderr
  files=list(dst.iterdir())
  count=sum(check(p,i) for p in files)
  if len(sys.argv)>3 and sys.argv[3]!='-':
   baseline=Path(sys.argv[3])/str(i)
   changed={p.name for p in files if p.read_bytes()!=(baseline/p.name).read_bytes()}
   assert changed==history_names,(i,changed)
   for name in changed:compare(dst/name,baseline/name)
   print('Binary differences',i,sorted(changed))
  assert len(files)==199
  if not i&1:assert count==72327
  if i&1:assert count==73563
  if i==0:
   for p in files:compare(p,reference/p.name)
  if i&2:assert (dst/'hotaru01').read_bytes()!=(outputs[i-2]/'hotaru01').read_bytes()
  if i&4:assert (dst/'hamaji01a').read_bytes()!=(outputs[i-4]/'hamaji01a').read_bytes()
  if len(sys.argv)>5:
   import shutil
   shutil.copytree(dst,Path(sys.argv[5])/str(i))
  outputs.append(dst)
  print('Mode',i,'messages',count,flush=True)
 bad=Path(work)/'bad.zip'
 with zipfile.ZipFile(tool/'Translation.zip') as z, zipfile.ZipFile(bad,'w') as out:
  for name in z.namelist():
   data=z.read(name)
   if name=='tables/hamaji01a.md':
    lines=data.decode('utf8').splitlines()
    c=lines[2].split('|')
    c[2]=c[-2]=' Broken '
    lines[2]='|'.join(c)
    data='\n'.join(lines).encode()
   out.writestr(name,data)
 result=subprocess.run([tool/'H2ORebuilder.exe','verify','--game',game,'--archive',bad],capture_output=True)
 assert result.returncode and b'Original differs' in result.stderr,result
 print('Corrupt Original correctly rejected')

 assert len(seen)==sum(map(len,edits.values())),len(seen)
 print('Context replacements checked:',len(seen))
 for kind in ['stale','duplicate']:
  with zipfile.ZipFile(tool/'Translation.zip') as z,zipfile.ZipFile(bad,'w') as out:
   for name in z.namelist():
    data=z.read(name)
    if name=='suffix_lines.md':
     lines=data.splitlines()
     if kind=='duplicate':lines.append(lines[4])
     else:
      parts=lines[4].split(b' | ',3)
      parts[2]=b'stale'
      lines[4]=b' | '.join(parts)
    if name=='suffix_lines.md':data=bytes([10]).join(lines)
    out.writestr(name,data)
  result=subprocess.run([tool/'H2ORebuilder.exe','verify','--game',game,'--archive',bad],capture_output=True)
  assert result.returncode and kind.encode() in result.stderr.lower(),result
  print(kind,'rejected')

 for reason in ('Stale','Duplicate','exceeds','Unknown'):
  with zipfile.ZipFile(tool/'Translation.zip') as z,zipfile.ZipFile(bad,'w') as out:
   for name in z.namelist():
    data=z.read(name)
    if name=='scr_lines.md':
     key,source,target=scr_edits[0]
     text=data.decode('utf8')
     if reason=='Stale':text=text.replace(source,'changed',1)
     if reason=='Duplicate':text+=f'\n| {key} | {source} | {target} |\n'
     if reason=='exceeds':text=text.replace(target,'x'*256,1)
     if reason=='Unknown':text=text.replace(key,'unknown:0001-0002',1)
     data=text.encode()
    out.writestr(name,data)
  result=subprocess.run([tool/'H2ORebuilder.exe','verify','--game',game,'--archive',bad],capture_output=True)
  assert result.returncode and reason.encode() in result.stderr,result
  print('SCR',reason,'rejected')
