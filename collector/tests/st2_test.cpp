#include "epson_st2.hpp"
#include <iostream>
using namespace inventory;
using Bytes=std::vector<std::uint8_t>;
void check(bool ok) { if (!ok) throw std::runtime_error("Test failed"); }
Bytes frame(Bytes body) {
    Bytes data={'@','B','D','C',' ','S','T','2',13,10,
                static_cast<std::uint8_t>(body.size()&255),
                static_cast<std::uint8_t>(body.size()>>8)};
    data.insert(data.end(),body.begin(),body.end()); return data;
}
void reject(const Bytes& b) {
    bool rejected=false;
    try { (void)parse_st2(b); } catch(const std::runtime_error&) { rejected=true; }
    check(rejected);
}
int main() {
    // Physical L364 counter bytes; synthetic serial to avoid publishing device identity.
    Bytes body={0x36,32,255,255,255,255,255,255,255,255,
      0xa2,0xaf,0,0,0xb5,0x53,0,0,0x36,1,0,0,
      255,255,255,255,0x0d,2,0,0,0,0,0,0,0x40,4,'T','E','S','T'};
    auto a=parse_st2(frame(body));
    check(a.paper_slots.size()==8 && !a.paper_slots[0] && !a.paper_slots[1] &&
      a.paper_slots[2]==44962 && a.paper_slots[3]==21429 && a.paper_slots[4]==310 &&
      !a.paper_slots[5] && a.paper_slots[6]==525 && a.paper_slots[7]==0 &&
      a.serial=="TEST" && !a.semantics_verified);
    Bytes standard(body.begin(),body.begin()+22); standard[1]=20;
    check(parse_st2(frame(standard)).paper_slots.size()==5);
    auto duplicate=standard; duplicate.insert(duplicate.end(),standard.begin(),standard.end());
    reject(frame(duplicate)); reject(frame({0x36,32,0})); reject(frame({0x36})); reject(frame({}));
    auto broken=frame(body); broken.pop_back(); reject(broken);
    auto bad_header=frame(body); bad_header[0]=0; reject(bad_header);
    auto bad_serial=body; bad_serial.back()=0; reject(frame(bad_serial));
    std::cout<<"ST2 parser tests passed\n";
}
