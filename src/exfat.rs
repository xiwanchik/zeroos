//! Bounded read-only exFAT 1.00 profile: 512-byte sectors, 4KiB clusters,
//! one FAT, single-cluster root/bitmap/upcase; ASCII names, at most 32 clusters/file.
use crate::{block::{Backend,Device},vfs::{Error,DirEntry,Filesystem},serial};
const CL:usize=4096;
fn u16at(b:&[u8],i:usize)->u16{u16::from_le_bytes(b[i..i+2].try_into().unwrap())}
fn u32at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn u64at(b:&[u8],i:usize)->u64{u64::from_le_bytes(b[i..i+8].try_into().unwrap())}
fn sum32(b:&[u8])->u32{b.iter().fold(0u32,|c,&x|c.rotate_right(1).wrapping_add(x as u32))}
fn set_sum(b:&[u8])->u16{b.iter().enumerate().filter(|(i,_)|*i!=2&&*i!=3).fold(0u16,|c,(_,&x)|c.rotate_right(1).wrapping_add(x as u16))}
fn hash(name:&[u8])->u16{name.iter().fold(0u16,|c,&x|c.rotate_right(1).wrapping_add(x.to_ascii_uppercase() as u16).rotate_right(1))}
fn read<B:Backend>(d:&mut Device<B>,offset:u64,out:&mut[u8])->Result<(),Error>{d.read_at(offset,out,&mut[0;512]).map_err(|_|Error::Io)}
fn boot<B:Backend>(d:&mut Device<B>,base:u64)->Result<[u8;512],Error>{
 let mut b=[0;512];let mut first=[0;512];let mut sum=0u32;
 for s in 0..11u64{read(d,(base+s)*512,&mut b)?;if s==0{first=b;}if (1..=8).contains(&s)&&u32at(&b,508)!=0xaa550000{return Err(Error::Format);}
  for (i,&x) in b.iter().enumerate(){if s==0&&[106,107,112].contains(&i){continue;}sum=sum.rotate_right(1).wrapping_add(x as u32);}}
 read(d,(base+11)*512,&mut b)?;if !b.chunks_exact(4).all(|x|u32at(x,0)==sum){return Err(Error::Format);}Ok(first)
}
#[derive(Clone,Copy)]
struct Layout{fat:u32,heap:u32,count:u32,root:u32}
impl Layout{
 fn parse(b:&[u8;512],blocks:u64)->Result<Self,Error>{
  if &b[3..11]!=b"EXFAT   "||b[11..64].iter().any(|&v|v!=0)||b[510..]!=[0x55,0xaa]||u16at(b,104)!=0x100||u16at(b,106)!=0||b[108..111]!=[9,3,1]||u64at(b,72)!=blocks{return Err(Error::Format);}
  let l=Self{fat:u32at(b,80),heap:u32at(b,88),count:u32at(b,92),root:u32at(b,96)};let fl=u32at(b,84);
  if l.fat<24||fl==0||u64::from(l.fat)+u64::from(fl)>u64::from(l.heap)||u64::from(fl)*128<u64::from(l.count)+2||l.count==0||l.count>32768||u64::from(l.heap)+u64::from(l.count)*8>blocks||!l.valid(l.root){return Err(Error::Format);}Ok(l)
 }
 fn valid(&self,c:u32)->bool{c>=2&&c-2<self.count}
 fn offset(&self,c:u32)->Result<u64,Error>{if !self.valid(c){return Err(Error::Chain);}Ok((u64::from(self.heap)+u64::from(c-2)*8)*512)}
 fn next<B:Backend>(&self,d:&mut Device<B>,c:u32)->Result<u32,Error>{if !self.valid(c){return Err(Error::Chain);}let mut b=[0;4];read(d,u64::from(self.fat)*512+u64::from(c)*4,&mut b)?;Ok(u32at(&b,0))}
}
#[derive(Clone,Copy)]
struct File{entry:DirEntry,first:u32,contiguous:bool}
pub(crate) struct Exfat<'a,B>{dev:&'a mut Device<B>,layout:Layout,root:[u8;CL],bitmap:[u8;CL],metadata:[u32;3]}
fn decode_set(b:&[u8])->Result<File,Error>{
 if b.len()<96||b[0]!=0x85||b[32]!=0xc0||usize::from(b[1])+1!=b.len()/32||set_sum(b)!=u16at(b,2)||u16at(b,4)&0x10!=0||!matches!(b[33],1|3){return Err(Error::Format);}
 let len=usize::from(b[35]);if len==0||len>64||b.len()/32!=2+len.div_ceil(15){return Err(Error::Format);}
 let mut name=[0;64];for i in 0..len{let p=64+(i/15)*32;if b[p]!=0xc1{return Err(Error::Format);}let c=u16at(b,p+2+(i%15)*2);if !(32..127).contains(&c)||b"\"*/:<>?\\|".contains(&(c as u8)){return Err(Error::Format);}name[i]=c as u8;}
 let size=u64at(b,56);let first=u32at(b,52);if hash(&name[..len])!=u16at(b,36)||u64at(b,40)!=size||(size==0)!=(first==0){return Err(Error::Format);}
 Ok(File{entry:DirEntry{name,len,size},first,contiguous:b[33]&2!=0})
}
impl<'a,B:Backend> Exfat<'a,B>{
 #[inline(never)]
 pub(crate) fn mount(dev:&'a mut Device<B>)->Result<Self,Error>{
  let g=dev.geometry();if g.block_bytes!=512{return Err(Error::Format);}let a=boot(dev,0)?;let b=boot(dev,12)?;if a!=b{return Err(Error::Format);}let l=Layout::parse(&a,g.blocks)?;
  let mut root=[0;CL];read(dev,l.offset(l.root)?,&mut root)?;if l.next(dev,l.root)?!=u32::MAX{return Err(Error::Format);}
  let(mut bm,mut up)=(None,None);let mut i=0;
  while i<CL {let e=&root[i..i+32];match e[0]{0=>break,0x81=>{if bm.is_some()||e[1]!=0{return Err(Error::Format);}bm=Some((u32at(e,20),u64at(e,24)));},0x82=>{if up.is_some(){return Err(Error::Format);}up=Some((u32at(e,20),u64at(e,24),u32at(e,4)));},0x85=>{let n=(usize::from(e[1])+1)*32;let set=root.get(i..i+n).ok_or(Error::Format)?;decode_set(set)?;i+=n;continue;},0x83=>{},x if x&0x80==0=>{},_=>return Err(Error::Format)}i+=32;}
  let (bc,bl)=bm.ok_or(Error::Format)?;let (uc,ul,cs)=up.ok_or(Error::Format)?;
  if bl!=u64::from(l.count).div_ceil(8)||ul<256||ul>CL as u64||ul%2!=0||bc==uc||bc==l.root||uc==l.root||l.next(dev,bc)?!=u32::MAX||l.next(dev,uc)?!=u32::MAX{return Err(Error::Format);}
  let mut bitmap=[0;CL];read(dev,l.offset(bc)?,&mut bitmap[..bl as usize])?;let mut table=[0;CL];read(dev,l.offset(uc)?,&mut table[..ul as usize])?;
  if sum32(&table[..ul as usize])!=cs||!(0..128).all(|i|u16at(&table,i*2)==(i as u8).to_ascii_uppercase() as u16){return Err(Error::Format);}
  let fs=Self{dev,layout:l,root,bitmap,metadata:[l.root,bc,uc]};if ![l.root,bc,uc].iter().all(|&c|fs.allocated(c)){return Err(Error::Format);}Ok(fs)
 }
 fn allocated(&self,c:u32)->bool{self.layout.valid(c)&&self.bitmap[((c-2)/8) as usize]&(1<<((c-2)%8))!=0}
 fn file(&self,index:usize)->Result<Option<File>,Error>{let mut i=0;let mut n=0;while i<CL{match self.root[i]{0=>break,0x85=>{let size=(usize::from(self.root[i+1])+1)*32;let f=decode_set(self.root.get(i..i+size).ok_or(Error::Format)?)?;if n==index{return Ok(Some(f));}n+=1;i+=size;},_=>i+=32}}Ok(None)}
 fn lookup(&self,name:&str)->Result<File,Error>{
  for i in 0..CL/32{let Some(f)=self.file(i)? else{break;};if f.entry.name()?.eq_ignore_ascii_case(name){return Ok(f);}}Err(Error::Missing)
 }
 // Validate the entire bounded allocation before exposing any file data.
 fn load_range(&mut self,f:File,offset:u64,out:&mut[u8])->Result<usize,Error>{
  let size=f.entry.size;
  if size>32*CL as u64{return Err(Error::Buffer);}
  let count=size.div_ceil(CL as u64) as usize;
  let bytes=size.saturating_sub(offset).min(out.len() as u64);
  if bytes==0{return Ok(0);}
  let mut chain=[0u32;32];let mut c=f.first;
  for i in 0..count{if !self.allocated(c)||self.metadata.contains(&c)||chain[..i].contains(&c){return Err(Error::Chain);}chain[i]=c;if f.contiguous{if i+1<count{c=c.checked_add(1).ok_or(Error::Chain)?;}}else{c=self.layout.next(self.dev,c)?;if i+1==count&&c!=u32::MAX{return Err(Error::Chain);}}}
  let end=offset+bytes;
  for (i,&c) in chain[..count].iter().enumerate(){
   let pos=i as u64*CL as u64;let start=pos.max(offset);let stop=(pos+CL as u64).min(end);
   if start<stop{read(self.dev,self.layout.offset(c)?+start-pos,&mut out[(start-offset) as usize..(stop-offset) as usize])?;}
  }
  Ok(bytes as usize)
 }
}
impl<B:Backend> Filesystem for Exfat<'_,B>{
 fn root_entry(&mut self,index:usize)->Result<Option<DirEntry>,Error>{Ok(self.file(index)?.map(|f|f.entry))}
 fn read_file(&mut self,name:&str,out:&mut[u8])->Result<usize,Error>{let f=self.lookup(name)?;if f.entry.size>out.len() as u64{return Err(Error::Buffer);}self.load_range(f,0,out)}
 fn stat_file(&mut self,name:&str)->Result<u64,Error>{Ok(self.lookup(name)?.entry.size)}
 fn read_range(&mut self,name:&str,offset:u64,out:&mut[u8])->Result<usize,Error>{let f=self.lookup(name)?;self.load_range(f,offset,out)}
}
#[inline(never)]
pub fn self_test<B:Backend>(dev:&mut Device<B>)->Option<()>{
 let mut fs=Exfat::mount(dev).ok()?;serial::line("EXFAT_BOOT_CHECKSUM_SELF_TEST_OK");serial::line("EXFAT_BITMAP_UPCASE_SELF_TEST_OK");
 let mut v=crate::vfs::Vfs::new();v.mount("exfat",&mut fs).ok()?;let mut out=[0xa5;5000];
 let e=v.root_entry("exfat",0).ok()??;if e.name().ok()? != "Fragmented data.bin"||e.size!=5000||v.root_entry("exfat",5).ok()?.is_some(){return None;}serial::line("EXFAT_DIRECTORY_SELF_TEST_OK");
 if v.read("/exfat/fragmented data.bin",&mut out)!=Ok(5000)||!out.iter().enumerate().all(|(i,&x)|x==((i*31+9)&255) as u8){return None;}serial::line("EXFAT_FRAGMENTED_SELF_TEST_OK");
 out.fill(0xa5);if v.read("/exfat/CONTIGUOUS FILE.BIN",&mut out)!=Ok(4200)||!out[..4200].iter().enumerate().all(|(i,&x)|x==((i*17+5)&255) as u8)||out[4200..].iter().any(|&x|x!=0xa5){return None;}serial::line("EXFAT_CONTIGUOUS_SELF_TEST_OK");
 out.fill(0xa5);if v.read("/exfat/Empty.txt",&mut out)!=Ok(0)||v.read("/exfat/Broken.bin",&mut out)!=Err(Error::Chain)||v.read("/exfat/Free.bin",&mut out)!=Err(Error::Chain)||v.read("/exfat/Missing.txt",&mut out)!=Err(Error::Missing)||v.read("/exfat/Fragmented data.bin",&mut out[..8])!=Err(Error::Buffer)||out.iter().any(|&x|x!=0xa5){return None;}
 serial::line("EXFAT_REJECTION_SELF_TEST_OK");serial::line("EXFAT_VFS_SELF_TEST_OK");serial::line("EXFAT_SELF_TEST_OK");Some(())
}
