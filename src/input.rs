//! BSP-only decoded input pipeline. Hardware IRQs only enqueue raw bytes.
use crate::{keyboard,mouse,serial};
const CAPACITY:usize=64;
#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum Event {Key(u8,bool),Pointer(mouse::Packet)}
struct Queue {data:[Option<(Event,u64)>;CAPACITY],head:usize,len:usize}
impl Queue {
    const fn new()->Self {Self{data:[None;CAPACITY],head:0,len:0}}
    fn push(&mut self,event:Event,tsc:u64)->bool {
        if self.len==CAPACITY {return false;}
        self.data[(self.head+self.len)%CAPACITY]=Some((event,tsc));
        self.len+=1;
        true
    }
    fn pop(&mut self)->Option<(Event,u64)> {
        if self.len==0 {return None;}
        let value=self.data[self.head].take();
        self.head=(self.head+1)%CAPACITY;
        self.len-=1;
        value
    }
    fn clear(&mut self) {*self=Self::new();}
}
// IRQ publication of the final byte -> decoded event delivery. Both
// timestamps come from the BSP; serial/reset and zero-motion packets excluded.
struct Latency {total:u64,ticks:[u64;CAPACITY]}
impl Latency {
    const fn new()->Self {Self{total:0,ticks:[0;CAPACITY]}}
    fn add(&mut self,start:u64,now:u64) {
        if start==0 || now<start {return;}
        self.ticks[(self.total%CAPACITY as u64) as usize]=now-start;
        self.total=self.total.saturating_add(1);
    }
    fn report(&self,kind:&str,rate:u64) {
        let n=self.total.min(CAPACITY as u64) as usize;
        let mut ticks=self.ticks;
        ticks[..n].sort_unstable();
        let rank=|p:usize|if n==0 {0} else {crate::timer::ticks_us(ticks[(n*p+99)/100-1],rate)};
        serial::write("ZEROOS_P2_INPUT_LATENCY TYPE=");serial::write(kind);
        serial::write(" N=");serial::number(n as u64);
        serial::write(" TOTAL=");serial::number(self.total);
        serial::write(" P50_US=");serial::number(rank(50));
        serial::write(" P95_US=");serial::number(rank(95));
        serial::write(" P99_US=");serial::number(rank(99));serial::line("");
    }
}
pub(crate) struct Input {
    queue:Queue, keys:keyboard::Decoder, mouse:mouse::Decoder,
    key_reported:bool,mouse_reported:bool,
    key_count:u64,mouse_count:u64,
    key_latency:Latency,mouse_latency:Latency,
}
impl Input {
    pub(crate) const fn new()->Self {
        Self{queue:Queue::new(),keys:keyboard::Decoder::new(),mouse:mouse::Decoder::new(),
            key_reported:false,mouse_reported:false,key_count:0,mouse_count:0,key_latency:Latency::new(),mouse_latency:Latency::new()}
    }
    fn enqueue(&mut self,event:Event,tsc:u64) {
        if !self.queue.push(event,tsc) {serial::line("INPUT_QUEUE_SELF_TEST_FAILED");crate::halt();}
    }
    fn feed(&mut self,raw:keyboard::Raw,mouse_ready:bool) {
        match raw {
            keyboard::Raw::Reset=>{
                self.queue.clear();
                self.keys=keyboard::Decoder::new();
                self.mouse.reset();
                self.enqueue(Event::Pointer(mouse::Packet{dx:0,dy:0,buttons:0}),0);
            },
            keyboard::Raw::Byte{aux:true,byte,valid,tsc}=>{
                if !valid {self.mouse.reset();}
                else if mouse_ready {if let Some(p)=self.mouse.feed(byte) {self.enqueue(Event::Pointer(p),tsc);}}
            },
            keyboard::Raw::Byte{aux:false,byte,valid,tsc}=>{
                if !valid {self.keys=keyboard::Decoder::new();}
                else if let Some(key)=self.keys.feed(byte) {self.enqueue(Event::Key(key,true),tsc);}
            },
        }
    }
    // Backpressure: do not consume a raw/serial byte without a free event slot.
    // At most 32 raw bytes and one serial byte per loop, leaving CPU time for tasks.
    pub(crate) fn pump(&mut self,ps2:bool,mouse_ready:bool)->bool {
        let mut active=self.queue.len!=0;
        if ps2 {
            for _ in 0..32 {
                if self.queue.len==CAPACITY {break;}
                let Some(raw)=keyboard::dequeue_byte() else {break;};
                active=true;
                self.feed(raw,mouse_ready);
            }
        }
        if self.queue.len<CAPACITY {
            if let Some(key)=serial::try_read() {
                self.enqueue(Event::Key(key,false),0);
                active=true;
            }
        }
        active
    }
    pub(crate) fn counts(&self)->(u64,u64) {(self.key_count,self.mouse_count)}
    pub(crate) fn report_latency(&self,rate:u64) {
        serial::line("");
        self.key_latency.report("KEY",rate);
        self.mouse_latency.report("MOUSE",rate);
    }
    pub(crate) fn next(&mut self)->Option<Event> {
        let (event,start)=self.queue.pop()?;
        let now=unsafe {crate::timer::tsc()};
        match event {
            Event::Key(_,true)=>{self.key_count=self.key_count.saturating_add(1);self.key_latency.add(start,now);},
            Event::Pointer(p) if p.dx!=0 || p.dy!=0=>{self.mouse_count=self.mouse_count.saturating_add(1);self.mouse_latency.add(start,now);},
            _=>{},
        }
        match event {
            Event::Key(_,true) if !self.key_reported=>{
                self.key_reported=true;
                serial::line("");serial::line("ZEROOS_P2_INPUT_KEY_OK");
            },
            Event::Pointer(_) if !self.mouse_reported=>{
                self.mouse_reported=true;
                serial::line("");serial::line("ZEROOS_P2_INPUT_MOUSE_OK");
            },
            _=>{},
        }
        Some(event)
    }
}
pub(crate) fn self_test()->bool {
    let mut q=Queue::new();
    for i in 0..CAPACITY {if !q.push(Event::Key(i as u8,true),i as u64+1) {return false;}}
    if q.push(Event::Key(255,false),256) {return false;}
    for i in 0..32 {if q.pop()!=Some((Event::Key(i as u8,true),i as u64+1)) {return false;}}
    for i in 64..96 {if !q.push(Event::Key(i as u8,false),i as u64+1) {return false;}}
    for i in 32..96 {if q.pop()!=Some((Event::Key(i as u8,i<64),i as u64+1)) {return false;}}
    if q.pop().is_some() {return false;}
    let mut x=Input::new();
    let raw=|aux,byte|keyboard::Raw::Byte{aux,byte,valid:true,tsc:byte as u64+1};
    x.feed(raw(true,8),true);x.feed(raw(false,0x23),true);
    x.feed(raw(true,5),true);x.feed(raw(true,0),true);
    x.feed(raw(false,0x12),true);
    if x.queue.pop().map(|(e,_)|e)!=Some(Event::Key(b'h',true))
        || x.queue.pop().map(|(e,_)|e)!=Some(Event::Pointer(mouse::Packet{dx:5,dy:0,buttons:0}))
        || x.queue.pop().map(|(e,_)|e)!=Some(Event::Key(b'e',true)) {return false;}
    x.feed(raw(false,0x2a),true);x.feed(raw(true,8),true);x.feed(raw(false,0x12),true);
    x.feed(keyboard::Raw::Reset,true);
    x.feed(raw(false,0x12),true);x.feed(raw(true,0),true);
    x.enqueue(Event::Key(b's',false),0);
    if x.queue.pop().map(|(e,_)|e)!=Some(Event::Pointer(mouse::Packet{dx:0,dy:0,buttons:0}))
        || x.queue.pop().map(|(e,_)|e)!=Some(Event::Key(b'e',true))
        || x.queue.pop().map(|(e,_)|e)!=Some(Event::Key(b's',false)) || x.queue.pop().is_some() {return false;}
    serial::line("ZEROOS_P2_INPUT_QUEUE_SELF_TEST_OK");
    true
}
