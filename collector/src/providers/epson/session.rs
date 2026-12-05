use super::st2::{parse_st2, EpsonStatus};
use crate::transport::d4::{self, MAX_FRAME};
use std::io::{Read, Write};

struct Session<T> { io: T, pending: Vec<u8> }
impl<T: Read + Write> Session<T> {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        // A short USB write is a protocol failure, not another packet.
        let n = self.io.write(bytes).map_err(|e| e.to_string())?;
        if n != bytes.len() { return Err("short USB write".into()); }
        Ok(())
    }
    fn frame(&mut self) -> Result<Vec<u8>, String> { self.frame_with_empty_limit(3) }
    fn frame_with_empty_limit(&mut self, limit: usize) -> Result<Vec<u8>, String> {
        let mut empty=0;
        loop {
            if self.pending.len() >= 6 {
                let n = usize::from(u16::from_be_bytes([self.pending[2], self.pending[3]]));
                if !(7..=MAX_FRAME).contains(&n) { return Err("bad D4 frame size".into()); }
                if self.pending.len() >= n { return Ok(self.pending.drain(..n).collect()); }
            }
            let mut bytes = [0; 4096];
            let n = self.io.read(&mut bytes).map_err(|e| e.to_string())?;
            if n == 0 {
                empty+=1;
                if empty>=limit {return Err(format!("empty USB read ({limit} consecutive reads)"));}
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            }
            empty=0;
            // USBPRINT can replay the complete response after returning its
            // incomplete prefix (physical L364 trace, v0.0.16).
            // Only replace an incomplete frame if the new read contains its
            // exact prefix AND the entire declared frame. Normal fragments
            // and coalesced replies continue through the stream buffer.
            if self.pending.len() >= 6 {
                let declared=usize::from(u16::from_be_bytes([self.pending[2],self.pending[3]]));
                if self.pending.len()<declared && n>=declared
                    && bytes[..n].starts_with(&self.pending) {
                    println!("D4_RX_PREFIX_REPLAY={} COMPLETE={declared}",self.pending.len());
                    self.pending.clear();
                }
            }
            self.pending.extend_from_slice(&bytes[..n]);
        }
    }
    fn command(&mut self, op: u8, args: &[u8]) -> Result<Vec<u8>, String> {
        self.send(&d4::control_command(op, args)?).map_err(|e|format!("D4 command {op:02X} TX: {e}"))?;
        // Credit request may respond slowly; do not retransmit it (credit is stateful).
        let frame=self.frame_with_empty_limit(if op==4 {8} else {3}).map_err(|e|format!("D4 command {op:02X} RX: {e}"))?;
        Ok(d4::control_reply(&frame, op).map_err(|e|format!("D4 command {op:02X}: {e}"))?.to_vec())
    }
    fn collect(&mut self) -> Result<EpsonStatus, String> { self.collect_with_credit(false) }
    fn collect_with_credit(&mut self, extended:bool) -> Result<EpsonStatus, String> {
        self.send(d4::EJL_INIT).map_err(|e|format!("EJL TX: {e}"))?;
        let ack = self.frame().map_err(|e|format!("EJL ACK RX: {e}"))?;
        d4::control_reply(&ack, 0x45).map_err(|e|format!("EJL ACK: {e}"))?;
        // Exit even if later commands or ST2 parsing fail.
        let result = (|| {
            if self.command(0, &[0x10])? != [0x10] { return Err("unexpected D4 revision".into()); }
            let socket = self.command(9, b"EPSON-CTRL")?;
            let sid = *socket.first().filter(|&&s| s != 0).ok_or("invalid socket")?;
            if socket.len() != 1 && &socket[1..] != b"EPSON-CTRL" {
                return Err("unexpected socket name".into());
            }
            let opened = self.command(1, &[sid,sid,255,255,255,255,255,255,255,255])?;
            let result = (|| {
                if opened.len()!=8 || opened[..2]!=[sid,sid] { return Err("invalid open channel".into()); }
                if u16::from_be_bytes([opened[2],opened[3]]) < 11 { return Err("MTU too small".into()); }
                if opened[6..8] == [0,0] {
                    // Full credit-request form observed in EWR; retain the L364-tested
                    // short variant for the first attempt.
                    let credit = if extended {self.command(4,&[sid,sid,255,255,0,1])?} else {self.command(4,&[sid,sid,0,1])?};
                    if credit.len()!=4 || credit[..2]!=[sid,sid] || credit[2..]==[0,0] {
                        return Err("no send credit".into());
                    }
                }
                self.send(&d4::encode(sid,sid,0,2,b"st\x01\0\x01")?)?;
                if self.command(3,&[sid,sid,0,1])? != [sid,sid] { return Err("bad credit acknowledgment".into()); }
                let response = self.frame().map_err(|e|format!("ST2 RX: {e}"))?;
                let frame = d4::decode(&response)?;
                if frame.source!=sid || frame.destination!=sid { return Err("wrong data channel".into()); }
                parse_st2(frame.payload).map_err(str::to_owned)
            })();
            let closed = self.command(2,&[sid,sid]).and_then(|r| if r==[sid,sid] { Ok(()) } else { Err("bad close response".into()) });
            finish(result, closed)
        })();
        let exited = self.command(8,&[]).and_then(|r| if r.is_empty() { Ok(()) } else { Err("bad exit response".into()) });
        finish(result, exited)
    }
}
fn finish<T>(result: Result<T,String>, cleanup: Result<(),String>) -> Result<T,String> {
    match (result,cleanup) {
        (Ok(v),Ok(())) => Ok(v),
        (Err(e),Ok(())) => Err(e),
        (Ok(_),Err(e)) => Err(format!("cleanup: {e}")),
        (Err(e),Err(c)) => Err(format!("{e}; cleanup: {c}")),
    }
}
/// Only call in a supervised worker with an exclusive USB handle.
pub fn collect<T: Read+Write>(io:T) -> Result<EpsonStatus,String> {
    let mut session=Session{io,pending:Vec::new()};
    let result=session.collect();
    // Only retry the narrow credit timeout after both cleanup acknowledgments.
    // Never resend a stateful request on the original open channel.
    if matches!(&result,Err(e) if e=="D4 command 04 RX: empty USB read (8 consecutive reads)") && session.pending.is_empty() {
        println!("D4_RETRY=EXTENDED_CREDIT_AFTER_CLEAN_EXIT");
        session.collect_with_credit(true)
    } else {result}
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Cursor};
    struct Trace { rx: Cursor<Vec<u8>>, tx: Vec<u8> }
    impl Read for Trace { fn read(&mut self,b:&mut[u8])->io::Result<usize>{ let n=b.len().min(13); self.rx.read(&mut b[..n]) } }
    impl Write for Trace {
        fn write(&mut self,b:&[u8])->io::Result<usize>{self.tx.extend_from_slice(b);Ok(b.len())}
        fn flush(&mut self)->io::Result<()> {Ok(())}
    }
    fn reply(rx:&mut Vec<u8>,op:u8,args:&[u8]) {
        let mut p=vec![op|128,0];p.extend_from_slice(args);
        rx.extend(d4::encode(0,0,1,0,&p).unwrap());
    }
    fn transcript(valid:bool)->(Trace,Vec<u8>){
        let mut rx=Vec::new();
        reply(&mut rx,0x45,&[]);reply(&mut rx,0,&[16]);
        reply(&mut rx,9,b"\x02EPSON-CTRL");
        reply(&mut rx,1,&[2,2,0,64,2,0,0,0]);
        reply(&mut rx,4,&[2,2,0,1]);reply(&mut rx,3,&[2,2]);
        let mut st=b"@BDC ST2\r\n\x22\0\x36\x20".to_vec();
        for v in [u32::MAX,u32::MAX,44962,21429,310,u32::MAX,525,0] {st.extend(v.to_le_bytes());}
        if !valid {st[0]=0;}
        rx.extend(d4::encode(2,2,0,1,&st).unwrap());
        reply(&mut rx,2,&[2,2]);reply(&mut rx,8,&[]);
        let mut expected=d4::EJL_INIT.to_vec();
        for (op,args) in [(0,&[16][..]),(9,&b"EPSON-CTRL"[..]),(1,&[2,2,255,255,255,255,255,255,255,255][..]),(4,&[2,2,0,1][..])] {
            expected.extend(d4::control_command(op,args).unwrap());
        }
        expected.extend(d4::encode(2,2,0,2,b"st\x01\0\x01").unwrap());
        for (op,args) in [(3,&[2,2,0,1][..]),(2,&[2,2][..]),(8,&[][..])] {
            expected.extend(d4::control_command(op,args).unwrap());
        }
        (Trace{rx:Cursor::new(rx),tx:Vec::new()},expected)
    }
    struct ChunkTrace { rx: std::collections::VecDeque<Vec<u8>>, tx: Vec<u8> }
    impl Read for ChunkTrace {
        fn read(&mut self,b:&mut[u8])->io::Result<usize>{
            let Some(chunk)=self.rx.pop_front() else { return Ok(0); };
            assert!(chunk.len()<=b.len());
            b[..chunk.len()].copy_from_slice(&chunk);
            Ok(chunk.len())
        }
    }
    impl Write for ChunkTrace {
        fn write(&mut self,b:&[u8])->io::Result<usize>{
            self.tx.extend_from_slice(b);Ok(b.len())
        }
        fn flush(&mut self)->io::Result<()> {Ok(())}
    }
    #[test]
    fn physical_init_prefix_replay_does_not_corrupt_next_reply(){
        // Preserve USB read boundaries from the physical Windows 11 log.
        let (trace,expected)=transcript(true);
        let stream=trace.rx.into_inner();
        for replay in [false,true] {
            let mut rx=std::collections::VecDeque::new();
            let mut offset=0;
            let mut frame_number=0;
            while offset<stream.len(){
                let n=usize::from(u16::from_be_bytes([stream[offset+2],stream[offset+3]]));
                let frame=&stream[offset..offset+n];
                if frame_number==1 {
                    assert_eq!(frame,&[0,0,0,9,1,0,0x80,0,0x10]);
                    rx.push_back(frame[..8].to_vec());
                    rx.push_back(if replay {frame.to_vec()} else {frame[8..].to_vec()});
                } else {rx.push_back(frame.to_vec());}
                offset+=n;
                frame_number+=1;
            }
            let mut session=Session{io:ChunkTrace{rx,tx:Vec::new()},pending:Vec::new()};
            let status=session.collect().unwrap();
            assert_eq!(status.paper_slots[2],Some(44962));
            assert_eq!(session.io.tx,expected);
            assert!(session.pending.is_empty());
            assert!(session.io.rx.is_empty());
        }
    }
    #[test]
    fn credit_wait_retries_reads_without_retransmitting_and_cleans_up() {
        let (trace,expected)=transcript(true);
        let stream=trace.rx.into_inner();
        for fail in [false,true] {
            let mut rx=std::collections::VecDeque::new();
            let mut offset=0;
            let mut i=0;
            while offset<stream.len() {
                let n=usize::from(u16::from_be_bytes([stream[offset+2],stream[offset+3]]));
                if i==4 {
                    for _ in 0..if fail {8} else {3} {rx.push_back(Vec::new());}
                }
                if !fail || !(4..=6).contains(&i) {rx.push_back(stream[offset..offset+n].to_vec());}
                offset+=n;
                i+=1;
            }
            let mut session=Session{io:ChunkTrace{rx,tx:Vec::new()},pending:Vec::new()};
            let result=session.collect();
            if fail {
                assert!(result.unwrap_err().contains("D4 command 04 RX: empty USB read (8 consecutive reads)"));
                let mut wanted=d4::EJL_INIT.to_vec();
                for (op,args) in [(0,&[16][..]),(9,&b"EPSON-CTRL"[..]),(1,&[2,2,255,255,255,255,255,255,255,255][..]),(4,&[2,2,0,1][..]),(2,&[2,2][..]),(8,&[][..])] {
                    wanted.extend(d4::control_command(op,args).unwrap());
                }
                assert_eq!(session.io.tx,wanted);
            } else {
                assert_eq!(result.unwrap().paper_slots[2],Some(44962));
                assert_eq!(session.io.tx,expected);
            }
            assert!(session.io.rx.is_empty());
        }
    }
    #[test]
    fn retries_extended_credit_only_after_successful_cleanup(){
        let (trace,expected)=transcript(true);
        let stream=trace.rx.into_inner();
        let mut frames=Vec::new();
        let mut offset=0;
        while offset<stream.len(){
            let n=usize::from(u16::from_be_bytes([stream[offset+2],stream[offset+3]]));
            frames.push(stream[offset..offset+n].to_vec());
            offset+=n;
        }
        for cleanup_ok in [true,false] {
            let mut rx=std::collections::VecDeque::new();
            rx.extend(frames[..4].iter().cloned());
            for _ in 0..8 {rx.push_back(Vec::new());}
            if cleanup_ok {
                rx.extend(frames[7..].iter().cloned());
                rx.extend(frames.iter().cloned());
            } else {
                for _ in 0..6 {rx.push_back(Vec::new());}
            }
            let mut io=ChunkTrace{rx,tx:Vec::new()};
            let result=collect(&mut io);
            let short=d4::control_command(4,&[2,2,0,1]).unwrap();
            let full=d4::control_command(4,&[2,2,255,255,0,1]).unwrap();
            let pos=expected.windows(short.len()).position(|w|w==short).unwrap();
            let mut first=expected[..pos+short.len()].to_vec();
            first.extend(d4::control_command(2,&[2,2]).unwrap());
            first.extend(d4::control_command(8,&[]).unwrap());
            if cleanup_ok {
                assert_eq!(result.unwrap().paper_slots[2],Some(44962));
                let mut second=expected.clone();
                second.splice(pos..pos+short.len(),full);
                first.extend(second);
            } else {
                assert!(result.unwrap_err().contains("cleanup:"));
            }
            assert_eq!(io.tx,first);
            assert!(io.rx.is_empty());
        }
    }
    #[test]
    fn extended_credit_form_changes_only_credit_request(){
        let (io,expected)=transcript(true);
        let mut s=Session{io,pending:Vec::new()};
        assert_eq!(s.collect_with_credit(true).unwrap().paper_slots[2],Some(44962));
        let short=d4::control_command(4,&[2,2,0,1]).unwrap();
        let full=d4::control_command(4,&[2,2,255,255,0,1]).unwrap();
        let pos=expected.windows(short.len()).position(|w|w==short).unwrap();
        let mut want=expected;
        want.splice(pos..pos+short.len(),full);
        assert_eq!(s.io.tx,want);
    }
    #[test]
    fn empty_reads_identify_ejl_stage(){
        let io=Trace{rx:Cursor::new(vec![]),tx:Vec::new()};
        let mut s=Session{io,pending:Vec::new()};
        let error=s.collect().unwrap_err();
        assert!(error.contains("EJL ACK RX: empty USB read"));
        assert_eq!(s.io.tx,d4::EJL_INIT);
    }
    #[test]
    fn l364_trace_and_cleanup(){
        for valid in [true,false] {
            let (io,expected)=transcript(valid);
            let mut s=Session{io,pending:Vec::new()};
            let result=s.collect();
            if valid {assert_eq!(result.unwrap().paper_slots[2],Some(44962));}
            else {assert!(result.is_err());}
            assert_eq!(s.io.tx,expected);
        }
    }
}
