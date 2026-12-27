"""Prepare the editor tables and a standalone runtime package. No game installation."""
from pathlib import Path
import hashlib, argparse, sys, json, zipfile, re, collections
F=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(F))
from ethornell_py.disassembler import V0_OPERAND_TEMPLATES,EthornellV0Disassembler
from ethornell_py.markdown_io import read_markdown_strings,decode_cell
from ethornell_py.ethornell_script import EthornellScript
from ru_f_translate import _FULL_TABLE

def cell(text):
    s=text.replace('\r\n','\n').replace('\r','\n').replace('\n',r'\n').replace('|',r'\|')
    for c,v in [(' ','&#32;'),('\t','&#9;')]:
        if s.startswith(c):s=v+s[1:]
        if s.endswith(c):s=s[:-1]+v
    assert decode_cell(s)==text.replace('\r\n','\n').replace('\r','\n')
    return s

def prepare(src,out,archive):
    out.mkdir(exist_ok=True,parents=True)
    inventory=collections.Counter()
    count=0
    scenes=sorted((F/'h2o_der').glob('*'))
    names=[]
    sources={}
    for p in scenes:
        md=src/(p.name+'.md')
        raw=p.read_bytes()
        jp=(F.parent/'scenario_rework/japanese/scenarios'/p.name).read_bytes()
        v,w=EthornellV0Disassembler(raw),EthornellV0Disassembler(jp)
        v.disassemble();w.disassemble()
        assert [op for _,op in v.instructions]==[op for _,op in w.instructions],p
        assert len(v.string_addresses)==len(w.string_addresses)
        names.append(p.name)
        sources[p.name]=dict(en=hashlib.sha256(raw).hexdigest(),jp=hashlib.sha256(jp).hexdigest())
        if not md.exists():
            assert not v.string_addresses,p
            continue
        read_markdown_strings(md,EthornellScript(raw).get_strings(),str)
        lines=md.read_bytes().decode('utf8').splitlines(True)
        has_jp=lines[0].rstrip().endswith('| Japanese |')
        def append(i,s):
            line=lines[i].rstrip('\r\n')
            end=lines[i][len(line):]
            if has_jp:
                boundaries=list(re.finditer(r'(?<!\\)\|',line))
                assert len(boundaries)==9,(md,i+1)
                line=line[:boundaries[-2].end()]
            assert line.endswith('|')
            lines[i]=line+' '+s+' |'+end
        append(0,'Japanese');append(1,'---')
        ids=iter(w.string_addresses)
        for i in range(2,len(lines)):
            if not lines[i].startswith('|'):continue
            a=next(ids).text_offset
            append(i,cell(jp[a:jp.index(0,a)].decode('cp932')))
            count+=1
            cells=re.split(r'(?<!\\)\|',lines[i])
            for text in cells[4:7]:
                inventory.update(re.findall(r'[А-Яа-яЁё]+[-‑](?:сан|кун|чан|тян|тама|сама|сам[уыое]|с[эе]мпай|с[эе]нпай|доно|с[эе]нс[эе]й)[а-яё]*\b',text))
        assert next(ids,None) is None
        dst=out/md.name
        dst.write_bytes(''.join(lines).encode('utf8'))
        read_markdown_strings(dst,EthornellScript(raw).get_strings(),str)
        if has_jp:
            assert dst.read_bytes()==md.read_bytes(),f'Japanese column changed: {md}'
    assert len(scenes)==199 and count==73563 and len(list(out.glob('*.md')))==167
    (out.parent/'suffix-audit.txt').write_text('\n'.join(f'{n} {x}' for x,n in inventory.most_common()),encoding='utf8')
    with zipfile.ZipFile(archive,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as z:
        for p in sorted(out.glob('*.md')):z.write(p,'tables/'+p.name)
        for n in ['scr.txt','page_breaks.txt','choices.md']:z.write(F/n,n)
        for n in ['suffixes.json','special_forms.json','suffix_lines.md','scr_lines.md']:z.write(Path(__file__).parent/n,n)
        z.writestr('metadata.json',json.dumps(dict(version=2,history=json.loads(Path(__file__).with_name("history.json").read_text("utf-8-sig")),sources=sources,scenes=names,ops=V0_OPERAND_TEMPLATES,ruf=_FULL_TABLE)))
    print(count,archive.stat().st_size)

if __name__=='__main__':
    cli=argparse.ArgumentParser()
    cli.add_argument('out',type=Path)
    cli.add_argument('archive',type=Path)
    cli.add_argument('--src',type=Path,default=F/'h2o_full_ruf')
    args=cli.parse_args()
    prepare(args.src,args.out,args.archive)
