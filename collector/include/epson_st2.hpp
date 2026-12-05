#pragma once
#include <array>
#include <cstdint>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>
namespace inventory {
struct EpsonStatus {
    std::vector<std::optional<std::uint32_t>> paper_slots;
    std::string serial;
    // Never export inferred counters as confirmed hardware measurements.
    bool semantics_verified = false;
};
inline EpsonStatus parse_st2(const std::vector<std::uint8_t>& data) {
    const std::string prefix = "@BDC ST2\r\n";
    if (data.size() < 12 || std::string(data.begin(), data.begin()+10) != prefix)
        throw std::runtime_error("Invalid ST2 header");
    const std::size_t len = data[10] | (std::size_t(data[11]) << 8);
    if (len != data.size()-12) throw std::runtime_error("Invalid ST2 length");
    EpsonStatus out;
    bool seen_paper=false, seen_serial=false;
    for (std::size_t pos=12; pos<data.size();) {
        if (data.size()-pos<2) throw std::runtime_error("Truncated TLV");
        const auto tag=data[pos++]; const std::size_t n=data[pos++];
        if (n>data.size()-pos) throw std::runtime_error("Truncated TLV value");
        if (tag==0x36) {
            if (seen_paper || (n!=20 && n!=32)) throw std::runtime_error("Invalid paper layout");
            seen_paper=true;
            for (std::size_t i=0;i<n;i+=4) {
                std::uint32_t v=0;
                for (std::size_t j=0;j<4;++j) v|=std::uint32_t(data[pos+i+j])<<(8*j);
                if (v==UINT32_MAX) out.paper_slots.emplace_back(std::nullopt);
                else out.paper_slots.emplace_back(v);
            }
        } else if (tag==0x40) {
            if (seen_serial || n==0 || n>64) throw std::runtime_error("Invalid serial field");
            seen_serial=true;
            for (std::size_t j=0;j<n;++j) {
                const auto c=data[pos+j];
                if (c<0x20 || c>0x7e) throw std::runtime_error("Invalid serial character");
            }
            out.serial.assign(data.begin()+pos,data.begin()+pos+n);
        }
        pos+=n;
    }
    if (!seen_paper) throw std::runtime_error("Missing paper count");
    return out;
}
}
