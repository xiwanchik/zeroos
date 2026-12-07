//! Read-only NTFS subset: 512-byte sectors, 1 KiB FILE records, MFT run mapping,
//! resident root and one level of external $I30 leaves, ASCII names, ordinary unnamed resident/nonresident data.
use crate::{block::{Backend,Device},vfs::{DirEntry,Error,Filesystem},serial};
const REC:usize=1024;
const INDEX:usize=4096;
fn u16(b:&[u8],p:usize)->u16 {u16::from_le_bytes(b[p..p+2].try_into().unwrap())}
fn u32(b:&[u8],p:usize)->u32 {u32::from_le_bytes(b[p..p+4].try_into().unwrap())}
fn u64(b:&[u8],p:usize)->u64 {u64::from_le_bytes(b[p..p+8].try_into().unwrap())}
fn fixup(b:&mut [u8;REC])->Result<(),Error>{
    if &b[..4]!=b"FILE" || u16(b,6)!=3 {return Err(Error::Format);}
    let p=u16(b,4) as usize;let first=u16(b,20) as usize;
    if p<42 || p%2!=0 || p+6>first || first>510 || first%8!=0 {return Err(Error::Format);}
    let seq=u16(b,p);if seq==0{return Err(Error::Format);}
    for i in 1..=2 {let end=i*512-2;if u16(b,end)!=seq{return Err(Error::Format);}let v=u16(b,p+i*2).to_le_bytes();b[end..end+2].copy_from_slice(&v);}
    let used=u32(b,24) as usize;
    if used<first+4 || used>REC || u32(b,28)!=REC as u32 || u64(b,32)!=0 || u16(b,22)&1==0 {return Err(Error::Format);}
    Ok(())
}
fn attr<'a>(b:&'a [u8;REC],kind:u32,name:&[u8])->Result<&'a [u8],Error>{
    let mut p=u16(b,20) as usize;let used=u32(b,24) as usize;
    let mut found=None;
    while p+4<=used {
        let t=u32(b,p);if t==u32::MAX{return found.ok_or(Error::Missing);}
        if p+16>used{return Err(Error::Format);}let n=u32(b,p+4) as usize;
        if n<24 || n%8!=0 || n>used-p{return Err(Error::Format);}
        let a=&b[p..p+n];let non=a[8];let min=if non==0{24}else if non==1{64}else{return Err(Error::Format);};
        if n<min || t==0x20{return Err(Error::Format);} // attribute lists unsupported
        let len=a[9] as usize;let off=u16(a,10) as usize;
        if len>0 && (off<min || off+len*2>n){return Err(Error::Format);}
        if t==kind && len==name.len() && (0..len).all(|i|u16(a,off+2*i)==u16::from(name[i])) {
            if found.is_some() || u16(a,12)!=0{return Err(Error::Format);}found=Some(a);
        }
        p+=n;
    }Err(Error::Format)
}
fn resident(a:&[u8])->Result<&[u8],Error>{
    if a[8]!=0{return Err(Error::Format);}let n=u32(a,16) as usize;let p=u16(a,20) as usize;
    if p<24 || p>a.len() || n>a.len()-p || (a[9]!=0 && p<(u16(a,10) as usize)+2*a[9] as usize){return Err(Error::Format);}Ok(&a[p..p+n])
}
#[derive(Clone,Copy)] struct Run{lcn:u64,count:u64}
#[derive(Clone,Copy)] struct Runs{items:[Run;16],len:usize,size:u64}
fn unsigned(b:&[u8])->u64{let mut x=[0;8];x[..b.len()].copy_from_slice(b);u64::from_le_bytes(x)}
fn runs(a:&[u8],clusters:u64,cluster:u64)->Result<Runs,Error>{
    if a[8]!=1 || u64(a,16)!=0 || u16(a,34)!=0{return Err(Error::Format);}
    let mut p=u16(a,32) as usize;let size=u64(a,48);let allocated=u64(a,40);
    if p<64 || p>=a.len() || (a[9]!=0 && p<(u16(a,10) as usize)+2*a[9] as usize) || u64(a,56)!=size || size>allocated{return Err(Error::Format);}
    let mut r=Runs{items:[Run{lcn:0,count:0};16],len:0,size};let mut lcn=0i64;let mut total=0u64;
    loop {
        let tag=*a.get(p).ok_or(Error::Format)?;p+=1;if tag==0{break;}
        let n=(tag&15) as usize;let d=(tag>>4) as usize;
        if n==0 || n>8 || d==0 || d>8 || p+n+d>a.len() || r.len==16{return Err(Error::Format);}
        let count=unsigned(&a[p..p+n]);p+=n;
        let mut delta=[if a[p+d-1]&128!=0{255}else{0};8];delta[..d].copy_from_slice(&a[p..p+d]);p+=d;
        lcn=lcn.checked_add(i64::from_le_bytes(delta)).ok_or(Error::Chain)?;
        if lcn<0 || count==0 || lcn as u64>=clusters || count>clusters-lcn as u64{return Err(Error::Chain);}
        let l=lcn as u64;if r.items[..r.len].iter().any(|q| l<q.lcn+q.count && q.lcn<l+count){return Err(Error::Chain);}
        total=total.checked_add(count).ok_or(Error::Chain)?;r.items[r.len]=Run{lcn:l,count};r.len+=1;
    }
    if total==0 || u64(a,24)!=total-1 || total.checked_mul(cluster)!=Some(allocated){return Err(Error::Chain);}Ok(r)
}
fn fixup_index(b:&mut [u8;INDEX],vcn:u64)->Result<(),Error>{
    if &b[..4]!=b"INDX" || u64(b,16)!=vcn || u16(b,6)!=9{return Err(Error::Format);}
    let p=u16(b,4) as usize;let first=u32(b,24) as usize;
    if p<40 || p%2!=0 || p+18>510 || first>INDEX-24 || p+18>24+first{return Err(Error::Format);}
    let seq=u16(b,p);if seq==0{return Err(Error::Format);}
    for i in 1..=8 {let end=i*512-2;if u16(b,end)!=seq{return Err(Error::Format);}let v=u16(b,p+2*i).to_le_bytes();b[end..end+2].copy_from_slice(&v);}
    Ok(())
}
struct Scan{index:usize,count:usize,found:Option<Entry>,seen:u64}
#[derive(Clone,Copy)] struct Entry{dir:DirEntry,reference:u64}
pub struct Ntfs<'a,B>{dev:&'a mut Device<B>,cluster:u64,clusters:u64,mft:u64,records:u64,mft_runs:Option<Runs>}
impl<'a,B:Backend> Ntfs<'a,B>{
    pub fn mount(dev:&'a mut Device<B>)->Result<Self,Error>{
        let mut b=[0;512];dev.read_blocks(0,1,&mut b).map_err(|_|Error::Io)?;
        let sectors=u64(&b,40);let spc=u64::from(b[13]);
        if &b[3..11]!=b"NTFS    " || b[510..]!=[0x55,0xaa] || u16(&b,11)!=512 || dev.geometry().block_bytes!=512 || spc==0 || spc>128 || !spc.is_power_of_two() || sectors>dev.geometry().blocks || sectors<16 || b[64]!=246{return Err(Error::Format);}
        let cluster=spc*512;let clusters=sectors/spc;let lcn=u64(&b,48);let mirror=u64(&b,56);
        if lcn==0 || lcn>=clusters || mirror==0 || mirror>=clusters || lcn==mirror || (clusters-lcn)*cluster<REC as u64 || (clusters-mirror)*cluster<REC as u64{return Err(Error::Format);}
        let mut fs=Self{dev,cluster,clusters,mft:lcn*cluster,records:1,mft_runs:None};
        let m=fs.record(0)?;let mut mirror_record=[0;REC];fs.read_at(mirror*cluster,&mut mirror_record)?;fixup(&mut mirror_record)?;
        if m!=mirror_record{return Err(Error::Format);}
        let r=runs(attr(&m,0x80,b"")?,clusters,cluster)?;
        if r.items[0].lcn!=lcn || r.items[0].count*cluster<REC as u64 || r.size%REC as u64!=0 || r.size<6*REC as u64{return Err(Error::Format);}
        fs.records=r.size/REC as u64;fs.mft_runs=Some(r);
        let root=fs.record(5)?;if u16(&root,22)&2==0{return Err(Error::Format);}fs.entry(0)?;Ok(fs)
    }
    fn read_at(&mut self,offset:u64,out:&mut [u8])->Result<(),Error>{self.dev.read_at(offset,out,&mut [0;512]).map_err(|_|Error::Io)}
    // Read a logical byte range from a validated run list, crossing extents.
    fn read_runs(&mut self,r:&Runs,mut offset:u64,mut out:&mut [u8])->Result<(),Error>{
        if offset>r.size || out.len() as u64>r.size-offset{return Err(Error::Chain);}
        for run in &r.items[..r.len] {
            let bytes=run.count*self.cluster;
            if offset>=bytes{offset-=bytes;continue;}
            let n=(bytes-offset).min(out.len() as u64) as usize;
            self.read_at(run.lcn*self.cluster+offset,&mut out[..n])?;
            let (_,rest)=out.split_at_mut(n);out=rest;offset=0;
            if out.is_empty(){return Ok(());}
        }
        if out.is_empty(){Ok(())}else{Err(Error::Chain)}
    }
    fn record(&mut self,id:u64)->Result<[u8;REC],Error>{
        if id>=self.records{return Err(Error::Format);}let mut b=[0;REC];
        let offset=id.checked_mul(REC as u64).ok_or(Error::Format)?;
        if let Some(r)=self.mft_runs{self.read_runs(&r,offset,&mut b)?;}
        else{if id!=0{return Err(Error::Format);}self.read_at(self.mft,&mut b)?;}
        fixup(&mut b)?;Ok(b)
    }
    fn entry(&mut self,index:usize)->Result<Option<Entry>,Error>{
        let root=self.record(5)?;let a=resident(attr(&root,0x90,b"$I30")?)?;
        if a.len()<32 || u32(a,0)!=0x30 || u32(a,4)!=1 || u32(a,8)!=INDEX as u32{return Err(Error::Format);}
        let external=a[28]==1;
        let alloc=if external {
            // Initial profile: cluster size equals index block size; resident bitmap.
            if self.cluster!=INDEX as u64 || a[12]!=1{return Err(Error::Format);}
            let r=runs(attr(&root,0xa0,b"$I30")?,self.clusters,self.cluster)?;
            let bitmap=resident(attr(&root,0xb0,b"$I30")?)?;
            if r.size==0 || r.size%INDEX as u64!=0 || r.size/INDEX as u64>64 || bitmap.len()<((r.size/INDEX as u64+7)/8) as usize{return Err(Error::Format);}
            Some((r,bitmap))
        }else{None};
        let mut state=Scan{index,count:0,found:None,seen:0};
        self.scan_node(&a[16..],u16(&root,16),alloc.as_ref(),&mut state)?;
        Ok(state.found)
    }
    // Walk the root and its leaf children in tree order. Never scan unreferenced
    // allocation blocks; repeated child VCNs and deeper trees fail closed.
    fn scan_node(&mut self,h:&[u8],seq:u16,alloc:Option<&(Runs,&[u8])>,state:&mut Scan)->Result<(),Error>{
        if h.len()<16 || h[12]>1 || (h[12]==1)!=alloc.is_some(){return Err(Error::Format);}
        let start=u32(h,0) as usize;let end=u32(h,4) as usize;let size=u32(h,8) as usize;
        if start<16 || start%8!=0 || start>end || end>size || size>h.len(){return Err(Error::Format);}
        let mut p=start;
        while p+16<=end {
            let n=u16(h,p+8) as usize;let k=u16(h,p+10) as usize;let flags=u16(h,p+12);
            let child=flags&1!=0;let last=flags&2!=0;
            let extra=if child{8}else{0};
            if flags&!3!=0 || child!=alloc.is_some() || n<16+extra || n%8!=0 || n>end-p || k>n-16-extra{return Err(Error::Format);}
            if child {
                let (r,bitmap)=alloc.ok_or(Error::Format)?;let vcn=u64(h,p+n-8);
                if vcn>=r.size/INDEX as u64 || vcn>=64 || bitmap[vcn as usize/8]&(1u8<<(vcn%8))==0 || state.seen&(1u64<<vcn)!=0{return Err(Error::Chain);}
                state.seen|=1u64<<vcn;
                let mut block=[0;INDEX];self.read_runs(r,vcn*INDEX as u64,&mut block)?;
                fixup_index(&mut block,vcn)?;
                self.scan_node(&block[24..],seq,None,state)?;
            }
            if last{return if k==0 && p+n==end{Ok(())}else{Err(Error::Format)};}
            if k<66{return Err(Error::Format);}let key=&h[p+16..p+16+k];let len=key[64] as usize;
            if len==0 || 66+len*2>k || key[65]>3 || u64(key,0)&0x0000_ffff_ffff_ffff!=5 || u64(key,0)>>48!=u64::from(seq){return Err(Error::Format);}
            let reference=u64(h,p);let id=reference&0x0000_ffff_ffff_ffff;
            if id>=24 && key[65]!=2 && u32(key,56)&0x1000_0000==0 {
                if len>64 || !(0..len).all(|j|{let c=u16(key,66+j*2);(32..127).contains(&c)}) || state.count>=64{return Err(Error::Format);}
                if state.count==state.index {let mut name=[0;64];for j in 0..len{name[j]=u16(key,66+j*2) as u8;}
                    state.found=Some(Entry{dir:DirEntry{name,len,size:u64(key,48)},reference});}
                state.count+=1;
            }p+=n;
        }Err(Error::Format)
    }
    // Resolve the same validated directory reference for whole-file and
    // ranged reads; reject duplicate names and stale MFT sequence numbers.
    fn file_record(&mut self,name:&str)->Result<(Entry,[u8;REC]),Error>{
        let mut found=None;
        for i in 0..64 {match self.entry(i)? {Some(e) if e.dir.name()?.eq_ignore_ascii_case(name)=>{if found.is_some(){return Err(Error::Format);}found=Some(e);},Some(_)=>{},None=>break}}
        let e=found.ok_or(Error::Missing)?;let b=self.record(e.reference&0x0000_ffff_ffff_ffff)?;
        if u16(&b,22)&2!=0 || u64::from(u16(&b,16))!=e.reference>>48{return Err(Error::Format);}
        Ok((e,b))
    }
}
impl<B:Backend> Filesystem for Ntfs<'_,B>{
    fn root_entry(&mut self,index:usize)->Result<Option<DirEntry>,Error>{Ok(self.entry(index)?.map(|e|e.dir))}
    fn read_file(&mut self,name:&str,out:&mut [u8])->Result<usize,Error>{
        let (e,b)=self.file_record(name)?;
        let a=attr(&b,0x80,b"")?;
        if a[8]==0 {let v=resident(a)?;if v.len() as u64!=e.dir.size{return Err(Error::Format);}if v.len()>out.len(){return Err(Error::Buffer);}out[..v.len()].copy_from_slice(v);return Ok(v.len());}
        let r=runs(a,self.clusters,self.cluster)?;if r.size!=e.dir.size{return Err(Error::Format);}if r.size>out.len() as u64{return Err(Error::Buffer);}
        let size=r.size as usize;self.read_runs(&r,0,&mut out[..size])?;Ok(size)
    }
    fn stat_file(&mut self,name:&str)->Result<u64,Error>{
        let (e,b)=self.file_record(name)?;
        let a=attr(&b,0x80,b"")?;
        let size=if a[8]==0 {resident(a)?.len() as u64}
            else {runs(a,self.clusters,self.cluster)?.size};
        if size!=e.dir.size{return Err(Error::Format);}
        Ok(size)
    }
    // Resident bytes come from a fixed-size verified FILE record.
    // Nonresident bytes use the existing bounded validated extent map.
    fn read_range(&mut self,name:&str,offset:u64,out:&mut [u8])->Result<usize,Error>{
        let (e,b)=self.file_record(name)?;
        let a=attr(&b,0x80,b"")?;
        if a[8]==0 {
            let v=resident(a)?;
            if v.len() as u64!=e.dir.size{return Err(Error::Format);}
            let n=e.dir.size.saturating_sub(offset).min(out.len() as u64) as usize;
            if n==0{return Ok(0);}
            let start=offset as usize;
            out[..n].copy_from_slice(&v[start..start+n]);
            return Ok(n);
        }
        let r=runs(a,self.clusters,self.cluster)?;
        if r.size!=e.dir.size{return Err(Error::Format);}
        let n=r.size.saturating_sub(offset).min(out.len() as u64) as usize;
        if n!=0 {self.read_runs(&r,offset,&mut out[..n])?;}
        Ok(n)
    }
}
pub fn self_test<B:Backend>(dev:&mut Device<B>)->Option<()> {
    let mut fs=Ntfs::mount(dev).ok()?;serial::line("NTFS_MOUNT_SELF_TEST_OK");
    let mut record=[0;REC];fs.read_at(fs.mft,&mut record).ok()?;let mut bad=record;bad[510]^=1;
    if fixup(&mut bad)!=Err(Error::Format) || fixup(&mut record).is_err(){return None;}
    serial::line("NTFS_MFT_FIXUP_SELF_TEST_OK");
    let map=fs.mft_runs?;if map.len!=2 || map.items[0].lcn!=4 || map.items[1].lcn!=32 || map.items[0].count!=4 || map.items[1].count!=4{return None;}
    let mut cross=[0;32];fs.read_runs(&map,4*4096-16,&mut cross).ok()?;if !cross.iter().enumerate().all(|(i,&v)|v==i as u8){return None;}
    // Check an actual record in the second MFT extent (not contiguous on disk).
    let r=fs.record(24).ok()?;if u32(&r,44)!=24{return None;}
    serial::line("NTFS_MFT_RUNS_SELF_TEST_OK");
    let root=fs.record(5).ok()?;let index=resident(attr(&root,0x90,b"$I30").ok()?).ok()?;
    if index[28]!=1{return None;}let allocation=runs(attr(&root,0xa0,b"$I30").ok()?,fs.clusters,fs.cluster).ok()?;
    let bitmap=resident(attr(&root,0xb0,b"$I30").ok()?).ok()?;
    let mut block=[0;INDEX];fs.read_runs(&allocation,0,&mut block).ok()?;
    let mut bad_index=block;bad_index[1022]^=1;
    if fixup_index(&mut bad_index,0)!=Err(Error::Format) || fixup_index(&mut block,1)!=Err(Error::Format) || fixup_index(&mut block,0).is_err(){return None;}
    serial::line("NTFS_INDX_FIXUP_SELF_TEST_OK");
    let mut state=Scan{index:0,count:0,found:None,seen:0};
    if fs.scan_node(&index[16..],u16(&root,16),Some(&(allocation,&[0u8][..])),&mut state)!=Err(Error::Chain){return None;}
    let mut state=Scan{index:0,count:0,found:None,seen:1};
    if fs.scan_node(&index[16..],u16(&root,16),Some(&(allocation,bitmap)),&mut state)!=Err(Error::Chain){return None;}
    serial::line("NTFS_INDEX_BOUNDS_SELF_TEST_OK");
    let a=attr(&r,0x80,b"").ok()?;let mut invalid=[0u8;128];
    if a.len()>invalid.len(){return None;}invalid[..a.len()].copy_from_slice(a);let p=u16(a,32) as usize;
    if p+2>=a.len(){return None;}invalid[p+2]=255;
    if !matches!(runs(&invalid[..a.len()],fs.clusters,fs.cluster),Err(Error::Chain)){return None;}
    let mut vfs=crate::vfs::Vfs::new();vfs.mount("ntfs",&mut fs).ok()?;
    let a=vfs.root_entry("ntfs",0).ok()??;let b=vfs.root_entry("ntfs",1).ok()??;
    if a.name().ok()? != "FRAG.BIN" || a.size!=5000 || b.name().ok()? != "SMALL.TXT" || b.size!=18 || vfs.root_entry("ntfs",2).ok()?.is_some(){return None;}
    serial::line("NTFS_ROOT_SELF_TEST_OK");serial::line("NTFS_INDEX_ALLOCATION_SELF_TEST_OK");let mut out=[0u8;5000];
    if vfs.read("/ntfs/small.txt",&mut out)!=Ok(18) || &out[..18]!=b"Hello from NTFS!\r\n"{return None;}
    serial::line("NTFS_RESIDENT_SELF_TEST_OK");
    if vfs.read("/ntfs/FRAG.BIN",&mut out)!=Ok(5000) || !out.iter().enumerate().all(|(i,&x)|x==((i*37+11)&255) as u8){return None;}
    serial::line("NTFS_NONRESIDENT_SELF_TEST_OK");let mut guard=[0xa5;16];
    if vfs.read("/ntfs/FRAG.BIN",&mut guard)!=Err(Error::Buffer) || vfs.read("/ntfs/MISSING.TXT",&mut guard)!=Err(Error::Missing) || guard!=[0xa5;16]{return None;}
    serial::line("NTFS_BOUNDS_SELF_TEST_OK");serial::line("NTFS_VFS_SELF_TEST_OK");serial::line("NTFS_SELF_TEST_OK");Some(())
}
