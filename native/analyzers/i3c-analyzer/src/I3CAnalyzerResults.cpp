#include "I3CAnalyzerResults.h"

#include "I3CAnalyzer.h"
#include "I3CAnalyzerSettings.h"

#include <AnalyzerHelpers.h>

#include <cstdio>
#include <fstream>
#include <sstream>
#include <string>

namespace
{
const char* DirectionText( const Frame& frame )
{
    // An IBI header and its payload are always target driven, so they are reads.
    // A Hot-Join Request uses the reserved address with W, so it is a write.
    if( frame.mType == I3C_FRAME_IBI || frame.mType == I3C_FRAME_IBI_PAYLOAD )
        return "Read";
    if( frame.mType == I3C_FRAME_HOT_JOIN )
        return "Write";
    if( frame.mType != I3C_FRAME_ADDRESS && frame.mType != I3C_FRAME_DATA && frame.mType != I3C_FRAME_CCC )
        return "";
    return ( frame.mFlags & I3C_FLAG_READ ) != 0 ? "Read" : "Write";
}

void Number( U64 value, DisplayBase base, U32 bits, char* result, U32 result_length )
{
    AnalyzerHelpers::GetNumberString( value, base, bits, result, result_length );
}

// Fixed-width binary rendering, used for HDR-DDR preambles and parity bits.
std::string Bits( U64 value, U32 width )
{
    std::string out;
    for( U32 index = 0; index < width; ++index )
        out += ( ( value >> ( width - 1 - index ) ) & 1 ) != 0 ? '1' : '0';
    return out;
}

// Only the HDR-DDR command and data words are 16 bits wide. The HDR CRC word is
// 8 bits, and every other frame type carries at most a byte.
bool IsHdrWord( U8 frame_type )
{
    return frame_type == I3C_FRAME_HDR_COMMAND || frame_type == I3C_FRAME_HDR_DATA;
}

const char* SdrReadTbitText( bool rising_high, bool falling_high )
{
    // MIPI I3C Basic v1.2 §5.1.2.3.4:
    // - Target drives SDA HIGH on the 9th rising edge when more data follows
    //   (CONT); if the Controller pulls SDA LOW before SCL falls, it aborts
    //   the read with a repeated START (CONT+ABORT).
    // - Target drives SDA LOW on the 9th rising edge to signal End-of-Data (END).
    if( !rising_high )
        return "END";
    return falling_high ? "CONT" : "CONT+ABORT";
}

const char* TbitText( bool high, bool address, bool read, bool falling )
{
    if( address )
        return falling ? ( high ? "ABORT" : "CONT" ) : ( high ? "NAK" : "ACK" );
    if( read )
        return SdrReadTbitText( high, falling );
    return high ? "PAR1" : "PAR0";
}
}

namespace
{
// Names follow MIPI I3C Basic v1.2, Table 16 "I3C Basic Common Command Codes".
// Broadcast CCCs occupy 0x00-0x7F, Direct CCCs occupy 0x80-0xFE, and 0xFF is
// reserved. Returns nullptr for codes Table 16 does not name individually;
// those are either held by a MIPI working group or left to vendor extension and
// are reported by range instead of being given an invented name.
const char* I3CCommonCommandNamed( U8 command )
{
    switch( command )
    {
        // Broadcast CCCs.
        case 0x00: return "ENEC (broadcast)";
        case 0x01: return "DISEC (broadcast)";
        case 0x02: return "ENTAS0 (broadcast)";
        case 0x03: return "ENTAS1 (broadcast)";
        case 0x04: return "ENTAS2 (broadcast)";
        case 0x05: return "ENTAS3 (broadcast)";
        case 0x06: return "RSTDAA (broadcast)";
        case 0x07: return "ENTDAA";
        case 0x08: return "DEFTGTS";
        case 0x09: return "SETMWL (broadcast)";
        case 0x0A: return "SETMRL (broadcast)";
        case 0x0B: return "ENTTM";
        case 0x0C: return "SETBUSCON";
        case 0x12: return "ENDXFER (broadcast)";
        case 0x1F: return "CCC dummy (HDR CCC flow)";
        case 0x20: return "ENTHDR0 (HDR-DDR)";
        case 0x21: return "ENTHDR1 (HDR-TSP)";
        case 0x22: return "ENTHDR2 (HDR-TSL)";
        case 0x23: return "ENTHDR3 (HDR-BT)";
        case 0x24: return "ENTHDR4";
        case 0x25: return "ENTHDR5";
        case 0x26: return "ENTHDR6";
        case 0x27: return "ENTHDR7";
        case 0x28: return "SETXTIME (broadcast)";
        case 0x29: return "SETAASA";
        case 0x2A: return "RSTACT (broadcast)";
        case 0x2B: return "DEFGRPA";
        case 0x2C: return "RSTGRPA (broadcast)";
        case 0x2D: return "MLANE (broadcast)";

        // Direct CCCs.
        case 0x80: return "ENEC (direct)";
        case 0x81: return "DISEC (direct)";
        case 0x82: return "ENTAS0 (direct)";
        case 0x83: return "ENTAS1 (direct)";
        case 0x84: return "ENTAS2 (direct)";
        case 0x85: return "ENTAS3 (direct)";
        case 0x86: return "RSTDAA (direct, deprecated)";
        case 0x87: return "SETDASA";
        case 0x88: return "SETNEWDA";
        case 0x89: return "SETMWL (direct)";
        case 0x8A: return "SETMRL (direct)";
        case 0x8B: return "GETMWL";
        case 0x8C: return "GETMRL";
        case 0x8D: return "GETPID";
        case 0x8E: return "GETBCR";
        case 0x8F: return "GETDCR";
        case 0x90: return "GETSTATUS";
        case 0x91: return "GETACCCR";
        case 0x92: return "ENDXFER (direct)";
        case 0x93: return "SETBRGTGT";
        case 0x94: return "GETMXDS";
        case 0x95: return "GETCAPS";
        case 0x96: return "SETROUTE";
        case 0x97: return "D2DXFER";
        case 0x98: return "SETXTIME (direct)";
        case 0x99: return "GETXTIME";
        case 0x9A: return "RSTACT (direct)";
        case 0x9B: return "SETGRPA";
        case 0x9C: return "RSTGRPA (direct)";
        case 0x9D: return "MLANE (direct)";

        default: return nullptr;
    }
}
}

I3CCommandClass I3CCommonCommandClass( U8 command )
{
    if( I3CCommonCommandNamed( command ) != nullptr )
        return I3C_CCC_DEFINED;
    if( ( command >= 0x61 && command <= 0x7F ) || ( command >= 0xE0 && command <= 0xFE ) )
        return I3C_CCC_VENDOR;
    return I3C_CCC_RESERVED;
}

const char* I3CCommonCommandName( U8 command )
{
    const char* named = I3CCommonCommandNamed( command );
    if( named != nullptr )
        return named;

    // Table 16 ranges that carry no individual command name.
    if( command <= 0x7F )
    {
        if( command >= 0x61 ) return "CCC (vendor/standards extension)";
        if( command >= 0x5C ) return "CCC (MIPI RIO WG reserved)";
        if( command >= 0x58 ) return "CCC (MIPI Debug WG reserved)";
        if( command >= 0x4D ) return "CCC (MIPI WG reserved)";
        if( command >= 0x49 ) return "CCC (MIPI Camera WG reserved)";
        return "CCC (MIPI I3C WG reserved)";
    }
    if( command == 0xFF ) return "CCC (MIPI I3C WG reserved)";
    if( command >= 0xE0 ) return "CCC (vendor/standards extension)";
    if( command >= 0xDB ) return "CCC (MIPI RIO WG reserved)";
    if( command >= 0xD7 ) return "CCC (MIPI Debug WG reserved)";
    if( command >= 0xC4 ) return "CCC (MIPI WG reserved)";
    if( command >= 0xC0 ) return "CCC (MIPI Camera WG reserved)";
    return "CCC (MIPI I3C WG reserved)";
}

const char* I3CCommonCommandPurpose( U8 command )
{
    switch( command )
    {
        case 0x00: case 0x80: return "enable target events";
        case 0x01: case 0x81: return "disable target events";
        case 0x02: case 0x82: return "enter activity state 0";
        case 0x03: case 0x83: return "enter activity state 1";
        case 0x04: case 0x84: return "enter activity state 2";
        case 0x05: case 0x85: return "enter activity state 3";
        case 0x06: case 0x86: return "reset dynamic addresses";
        case 0x07: return "assign dynamic addresses";
        case 0x08: return "define target list";
        case 0x09: case 0x89: return "set max write length";
        case 0x0A: case 0x8A: return "set max read length";
        case 0x0B: return "enter test mode";
        case 0x0C: return "set bus context";
        case 0x12: case 0x92: return "HDR transfer end procedure";
        case 0x20: return "enter HDR-DDR mode";
        case 0x23: return "enter HDR-BT mode";
        case 0x28: case 0x98: return "exchange timing information";
        case 0x29: return "use static address as dynamic";
        case 0x2A: case 0x9A: return "target reset action";
        case 0x87: return "assign dynamic from static";
        case 0x88: return "assign new dynamic address";
        case 0x8B: return "get max write length";
        case 0x8C: return "get max read length";
        case 0x8D: return "get 48-bit provisioned ID";
        case 0x8E: return "get bus characteristics";
        case 0x8F: return "get device characteristics";
        case 0x90: return "get device status";
        case 0x91: return "get accept controller role";
        case 0x93: return "set bridge targets";
        case 0x94: return "get max data speed";
        case 0x95: return "get optional capabilities";
        case 0x96: return "set route";
        case 0x99: return "get timing support";
        default: return "";
    }
}

bool I3CCommandIsUnsupportedHdrMode( U8 command )
{
    return command >= 0x21 && command <= 0x27;
}

bool I3CSdrWriteParityHigh( U8 data )
{
    U8 ones = 0;
    for( U8 bit = 0; bit < 8; ++bit )
        ones = static_cast< U8 >( ones + ( ( data >> bit ) & 1 ) );
    return ( ones & 1 ) == 0;
}

const char* I3CMdbGroupName( U8 mdb )
{
    // I3C Basic 4.3.6.2.1, Table 13 and Table 14: the Mandatory Data Byte splits
    // into a three bit Interrupt Group Identifier, MDB[7:5], and a five bit
    // Specific Interrupt Identifier, MDB[4:0].
    switch( mdb >> 5 )
    {
        case 0x0: return "user defined / vendor reserved";
        case 0x1:
            switch( mdb & 0x1F )
            {
                case 0x0D: return "I3C WG error, additional data bytes follow";
                case 0x0E: return "I3C WG generic error, no additional data";
                case 0x12: return "I3C WG monitoring devices interrupt enabling";
                case 0x17: return "I3C WG D2DT identifier";
                default: return "MIPI I3C WG reserved";
            }
        case 0x5: return "pending read notification";
        default: return "reserved";
    }
}

I3CAnalyzerResults::I3CAnalyzerResults( I3CAnalyzer* analyzer, I3CAnalyzerSettings* settings )
    : AnalyzerResults(), mSettings( settings ), mAnalyzer( analyzer )
{
}

I3CAnalyzerResults::~I3CAnalyzerResults()
{
}

void I3CAnalyzerResults::GenerateBubbleText( U64 frame_index, Channel& /*channel*/, DisplayBase display_base )
{
    ClearResultStrings();
    const Frame frame = GetFrame( frame_index );
    char value[ 128 ];
    std::stringstream text;

    switch( frame.mType )
    {
        case I3C_FRAME_START:
            AddResultString( "S" );
            AddResultString( "START" );
            AddResultString( "I3C START" );
            return;
        case I3C_FRAME_RESTART:
            AddResultString( "Sr" );
            AddResultString( "rSTART" );
            AddResultString( "I3C repeated START" );
            return;
        case I3C_FRAME_STOP:
            AddResultString( "P" );
            AddResultString( "STOP" );
            AddResultString( "I3C STOP" );
            return;
        case I3C_FRAME_HDR_RESTART:
            AddResultString( "[H]Sr" );
            AddResultString( "[HDR] restart" );
            AddResultString( "HDR restart - bus stays in HDR mode" );
            return;
        case I3C_FRAME_HDR_EXIT:
            AddResultString( "[H]P" );
            AddResultString( "[HDR] exit" );
            AddResultString( "HDR exit - bus returns to SDR mode" );
            return;
        case I3C_FRAME_TARGET_RESET:
            AddResultString( "!TR" );
            AddResultString( "TGT RESET" );
            AddResultString( "I3C Target Reset" );
            return;
        case I3C_FRAME_ADDRESS:
        {
            const bool read = ( frame.mFlags & I3C_FLAG_READ ) != 0;
            // Only the desynchronised case sets the warning flag on an address
            // frame, so it is unambiguous here.
            const bool desynchronised = ( frame.mFlags & DISPLAY_AS_WARNING_FLAG ) != 0;
            Number( frame.mData1, display_base, 7, value, sizeof( value ) );
            text << ( desynchronised ? "[?] " : "" ) << ( read ? "R" : "W" ) << "[" << value << "]";
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << ( read ? "R" : "W" ) << "[" << value << "] "
                 << TbitText( ( frame.mFlags & I3C_FLAG_TBIT_RISING_HIGH ) != 0, true, read, false );
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "I3C " << ( read ? "read" : "write" ) << " address " << value << " + "
                 << TbitText( ( frame.mFlags & I3C_FLAG_TBIT_RISING_HIGH ) != 0, true, read, false ) << " + "
                 << TbitText( ( frame.mFlags & I3C_FLAG_TBIT_FALLING_HIGH ) != 0, true, read, true );
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_HOT_JOIN:
        {
            // Unambiguous: 7'h02 is reserved to I3C and the controller shall not
            // use it, so this address can only come from a target.
            Number( frame.mData1, display_base, 7, value, sizeof( value ) );
            text << "[HJ]" << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "[HJ] Hot-Join request " << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "I3C Hot-Join Request: reserved address 0x02 driven with W after a plain START "
                 << "(Section 4.3.5)";
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_IBI:
        {
            // The address header after a plain START is arbitrable and any
            // target may drive into it (4.3.2.2.1); after a repeated START it is
            // push-pull and targets are forbidden from emitting (4.3.2.2.4). The
            // controller also normally starts a frame with 7'h7E (4.3.2.2.3), so
            // a different read address in an arbitrable header means a target won
            // it. What cannot be excluded is a controller private read that
            // itself began with a plain START, nor an IBI that lost arbitration
            // on the RnW bit and left no trace at all.
            const bool accepted = ( frame.mData2 & 1 ) == 0;
            Number( frame.mData1, display_base, 7, value, sizeof( value ) );
            // The narrowest form carries the outcome too, so it stays readable
            // even when the bubble is too small for the full sentence.
            text << ( accepted ? "[IBI]" : "[!IBI]" ) << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << ( accepted ? "[IBI] accepted " : "[IBI] refused " ) << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "I3C In-Band Interrupt: target " << value << " won the arbitrable header ("
                 << ( accepted ? "controller ACKed" : "controller NACKed - request refused" )
                 << "). A controller private read started with a plain START looks the same.";
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_IBI_PAYLOAD:
        {
            const bool mandatory = frame.mData2 == 0;
            Number( frame.mData1, display_base, 8, value, sizeof( value ) );
            text << ( mandatory ? "[MDB]" : "[IBI]" ) << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            const bool read_rising_high = ( frame.mFlags & I3C_FLAG_TBIT_RISING_HIGH ) != 0;
            const bool read_falling_high = ( frame.mFlags & I3C_FLAG_TBIT_FALLING_HIGH ) != 0;
            const char* tbit = SdrReadTbitText( read_rising_high, read_falling_high );
            if( mandatory )
            {
                text << "[MDB] " << value << " " << I3CMdbGroupName( static_cast< U8 >( frame.mData1 ) );
                AddResultString( text.str().c_str() );
                text.str( "" );
                text << "I3C IBI Mandatory Data Byte " << value << " (group: "
                     << I3CMdbGroupName( static_cast< U8 >( frame.mData1 ) ) << ", specific interrupt id "
                     << ( frame.mData1 & 0x1F ) << ") + " << tbit;
                AddResultString( text.str().c_str() );
                return;
            }
            text << "[IBI] payload byte " << frame.mData2 << " = " << value << " + " << tbit;
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_DATA:
        {
            const bool read = ( frame.mFlags & I3C_FLAG_READ ) != 0;
            const bool parity_error = ( frame.mFlags & I3C_FLAG_PARITY_ERROR ) != 0;
            const bool parity_high = ( frame.mFlags & I3C_FLAG_TBIT_RISING_HIGH ) != 0;
            Number( frame.mData1, display_base, 8, value, sizeof( value ) );

            if( parity_error )
            {
                // A parity mismatch is the one thing the spec calls a violation
                // in an otherwise ordinary SDR data word, so it replaces the
                // plain byte rather than being appended to it.
                text << "!" << value;
                AddResultString( text.str().c_str() );
                text.str( "" );
                text << "I3C write " << value << " parity error";
                AddResultString( text.str().c_str() );
                text.str( "" );
                text << "I3C write " << value << " parity error: expected "
                     << ( I3CSdrWriteParityHigh( static_cast< U8 >( frame.mData1 ) ) ? "PAR1" : "PAR0" )
                     << ", got " << ( parity_high ? "PAR1" : "PAR0" );
                AddResultString( text.str().c_str() );
                return;
            }

            AddResultString( value );
            text << ( read ? "R " : "W " ) << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "I3C " << ( read ? "read" : "write" ) << " data " << value << " + "
                 << ( read ? SdrReadTbitText( parity_high, ( frame.mFlags & I3C_FLAG_TBIT_FALLING_HIGH ) != 0 )
                           : ( parity_high ? "PAR1" : "PAR0" ) );
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_CCC:
        {
            const U8 code = static_cast< U8 >( frame.mData1 );
            const char* name = I3CCommonCommandName( code );
            const char* purpose = I3CCommonCommandPurpose( code );
            const I3CCommandClass command_class = I3CCommonCommandClass( code );
            Number( frame.mData1, display_base, 8, value, sizeof( value ) );

            // The narrowest form carries a bracketed tag. This is what keeps a
            // CCC legible when the bubble is too small for its name: a plain
            // hexadecimal byte there would be indistinguishable from I2C data.
            text << "[C]" << value;
            AddResultString( text.str().c_str() );
            text.str( "" );

            if( command_class != I3C_CCC_DEFINED )
            {
                text << "[C]" << value
                     << ( command_class == I3C_CCC_VENDOR ? " vendor" : " reserved" );
                AddResultString( text.str().c_str() );
                text.str( "" );
                text << name << " " << value << " - not defined in I3C Basic v1.2";
                AddResultString( text.str().c_str() );
                return;
            }

            if( I3CCommandIsUnsupportedHdrMode( code ) )
            {
                text << "[C] " << name;
                AddResultString( text.str().c_str() );
                text.str( "" );
                text << "CCC " << name << " " << value
                     << " - HDR mode not decoded, SDR output is unreliable after this";
                AddResultString( text.str().c_str() );
                return;
            }

            if( purpose[ 0 ] != '\0' )
            {
                text << "[C] " << name;
                AddResultString( text.str().c_str() );
                text.str( "" );
                text << "CCC " << name << " " << value << " (" << purpose << ")";
                AddResultString( text.str().c_str() );
                return;
            }

            text << "[C] " << name << " " << value;
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_ENTDAA:
        {
            const U64 index = frame.mData2 + 1;
            Number( frame.mData1, display_base, 8, value, sizeof( value ) );
            text << "[DAA]" << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "[DAA] " << index << "/8 = " << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "ENTDAA payload byte " << index << " of 8 (48-bit PID, BCR, DCR) = " << value;
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_HDR_COMMAND:
        case I3C_FRAME_HDR_DATA:
        {
            const bool command = frame.mType == I3C_FRAME_HDR_COMMAND;
            const U64 preamble = ( frame.mData2 >> 2 ) & 0x3;
            const U64 parity = frame.mData2 & 0x3;
            Number( frame.mData1, display_base, 16, value, sizeof( value ) );
            text << "[H]" << ( command ? "CMD " : "DAT " ) << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "[H] " << ( command ? "CMD " : "DAT " ) << value << " PRE=" << Bits( preamble, 2 )
                 << " P=" << Bits( parity, 2 );
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "HDR-DDR " << ( command ? "command" : "data" ) << " word " << value << " (preamble 0b"
                 << Bits( preamble, 2 ) << ", parity 0b" << Bits( parity, 2 ) << ")";
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_HDR_CRC:
        {
            const U64 preamble = frame.mData2 & 0x3;
            Number( frame.mData1, display_base, 8, value, sizeof( value ) );
            text << "[H]CRC " << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "[H] CRC " << value << " PRE=" << Bits( preamble, 2 );
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "HDR-DDR CRC word " << value << " (preamble 0b" << Bits( preamble, 2 )
                 << ") - not verified against CRC-5";
            AddResultString( text.str().c_str() );
            return;
        }
        case I3C_FRAME_HDR_PREAMBLE:
            Number( frame.mData1, display_base, 2, value, sizeof( value ) );
            text << "[H]PRE " << Bits( frame.mData1, 2 );
            AddResultString( text.str().c_str() );
            text.str( "" );
            text << "HDR-DDR preamble 0b" << Bits( frame.mData1, 2 );
            AddResultString( text.str().c_str() );
            return;
        case I3C_FRAME_ERROR:
        default:
        {
            // The warning flag distinguishes a byte left incomplete because the
            // capture began mid-transfer, where the phase is a guess, from a STOP
            // or repeated START that really did land mid-byte.
            const bool desynchronised = ( frame.mFlags & DISPLAY_AS_WARNING_FLAG ) != 0;
            Number( frame.mData1, display_base, 8, value, sizeof( value ) );
            AddResultString( desynchronised ? "[?]" : "!" );
            text << "I3C error " << value;
            AddResultString( text.str().c_str() );
            text.str( "" );
            if( desynchronised )
                text << "I3C partial byte " << value << " (" << frame.mData2
                     << " of 8 bits). The capture began part way through a transfer, so byte "
                        "boundaries are guessed until the first START or STOP; frames before "
                        "that point are not trustworthy.";
            else
                text << "I3C error: " << value << " is an incomplete byte (" << frame.mData2
                     << " of 8 data bits before STOP or repeated START)";
            AddResultString( text.str().c_str() );
            return;
        }
    }
}

void I3CAnalyzerResults::GenerateExportFile( const char* file, DisplayBase display_base, U32 /*export_type_user_id*/ )
{
    std::ofstream stream( file, std::ios::out | std::ios::trunc );
    if( !stream.is_open() )
        return;

    stream << "Time [s],Frame,Value,Direction,T-bit rising,T-bit falling,Preamble,Parity,CRC,Details\n";
    const U64 trigger_sample = mAnalyzer->GetTriggerSample();
    const U32 sample_rate = mAnalyzer->GetSampleRate();
    const U64 frame_count = GetNumFrames();

    for( U64 index = 0; index < frame_count; ++index )
    {
        const Frame frame = GetFrame( index );
        char time[ 128 ];
        char value[ 128 ];
        AnalyzerHelpers::GetTimeString( frame.mStartingSampleInclusive, trigger_sample, sample_rate, time,
                                        sizeof( time ) );
        Number( frame.mData1, display_base, IsHdrWord( frame.mType ) ? 16 : 8, value, sizeof( value ) );

        const char* frame_name = "error";
        switch( frame.mType )
        {
            case I3C_FRAME_START: frame_name = "start"; break;
            case I3C_FRAME_RESTART: frame_name = "restart"; break;
            case I3C_FRAME_STOP: frame_name = "stop"; break;
            case I3C_FRAME_ADDRESS: frame_name = "address"; break;
            case I3C_FRAME_IBI: frame_name = "ibi"; break;
            case I3C_FRAME_IBI_PAYLOAD: frame_name = "ibi_payload"; break;
            case I3C_FRAME_HOT_JOIN: frame_name = "hot_join"; break;
            case I3C_FRAME_DATA: frame_name = "data"; break;
            case I3C_FRAME_CCC: frame_name = "ccc"; break;
            case I3C_FRAME_ENTDAA: frame_name = "entdaa"; break;
            case I3C_FRAME_HDR_PREAMBLE: frame_name = "hdr_preamble"; break;
            case I3C_FRAME_HDR_COMMAND: frame_name = "hdr_cmd"; break;
            case I3C_FRAME_HDR_DATA: frame_name = "hdr_data"; break;
            case I3C_FRAME_HDR_CRC: frame_name = "hdr_crc"; break;
            case I3C_FRAME_HDR_RESTART: frame_name = "hdr_restart"; break;
            case I3C_FRAME_HDR_EXIT: frame_name = "hdr_exit"; break;
            case I3C_FRAME_TARGET_RESET: frame_name = "target_reset"; break;
            default: break;
        }

        const U64 preamble = frame.mType == I3C_FRAME_HDR_CRC
                                 ? frame.mData2
                                 : ( frame.mType == I3C_FRAME_HDR_DATA || frame.mType == I3C_FRAME_HDR_COMMAND
                                         ? ( frame.mData2 >> 2 )
                                         : 0 );
        const U64 parity = frame.mType == I3C_FRAME_HDR_DATA || frame.mType == I3C_FRAME_HDR_COMMAND
                               ? ( frame.mData2 & 0x3 )
                               : 0;
        stream << time << ',' << frame_name << ',' << value << ',' << DirectionText( frame ) << ','
               << ( ( frame.mFlags & I3C_FLAG_TBIT_RISING_HIGH ) != 0 ) << ','
               << ( ( frame.mFlags & I3C_FLAG_TBIT_FALLING_HIGH ) != 0 ) << ','
               << preamble << ',' << parity << ',' << ( frame.mType == I3C_FRAME_HDR_CRC ? frame.mData1 : 0 )
               << ',';
        if( frame.mType == I3C_FRAME_CCC )
            stream << I3CCommonCommandName( static_cast< U8 >( frame.mData1 ) );
        else if( frame.mType == I3C_FRAME_IBI )
            stream << "In-Band Interrupt candidate (read header after a plain START)";
        else if( frame.mType == I3C_FRAME_HOT_JOIN )
            stream << "Hot-Join Request (reserved address 0x02 with W after a plain START)";
        else if( frame.mType == I3C_FRAME_IBI_PAYLOAD )
        {
            if( frame.mData2 == 0 )
                stream << "IBI Mandatory Data Byte, group " << I3CMdbGroupName( static_cast< U8 >( frame.mData1 ) );
            else
                stream << "IBI payload byte";
        }
        else if( frame.mType == I3C_FRAME_ERROR )
            stream << "partial or invalid I3C symbol";
        stream << '\n';

        if( UpdateExportProgressAndCheckForCancel( index, frame_count ) )
            return;
    }
}

void I3CAnalyzerResults::GenerateFrameTabularText( U64 frame_index, DisplayBase display_base )
{
#ifdef SUPPORTS_PROTOCOL_SEARCH
    ClearTabularText();
    const Frame frame = GetFrame( frame_index );
    char value[ 128 ];
    Number( frame.mData1, display_base, IsHdrWord( frame.mType ) ? 16 : 8, value, sizeof( value ) );

    // Protocol search matches against this text, so include the CCC name as
    // well as the byte value. Searching for "ENTDAA" should find the frames.
    switch( frame.mType )
    {
        case I3C_FRAME_CCC:
            AddTabularText( I3CCommonCommandName( static_cast< U8 >( frame.mData1 ) ), value );
            return;
        case I3C_FRAME_ADDRESS:
            AddTabularText( ( frame.mFlags & I3C_FLAG_READ ) != 0 ? "Read" : "Write", value );
            return;
        case I3C_FRAME_IBI:
            AddTabularText( "In-Band Interrupt", value );
            return;
        case I3C_FRAME_IBI_PAYLOAD:
            AddTabularText( frame.mData2 == 0 ? "IBI Mandatory Data Byte" : "IBI payload", value );
            return;
        case I3C_FRAME_HOT_JOIN:
            AddTabularText( "Hot-Join Request", value );
            return;
        case I3C_FRAME_START: AddTabularText( "START" ); return;
        case I3C_FRAME_RESTART: AddTabularText( "repeated START" ); return;
        case I3C_FRAME_STOP: AddTabularText( "STOP" ); return;
        case I3C_FRAME_ENTDAA: AddTabularText( "ENTDAA payload", value ); return;
        case I3C_FRAME_HDR_RESTART: AddTabularText( "HDR restart" ); return;
        case I3C_FRAME_HDR_EXIT: AddTabularText( "HDR exit" ); return;
        case I3C_FRAME_TARGET_RESET: AddTabularText( "Target Reset" ); return;
        case I3C_FRAME_HDR_COMMAND: AddTabularText( "HDR-DDR command", value ); return;
        case I3C_FRAME_HDR_DATA: AddTabularText( "HDR-DDR data", value ); return;
        case I3C_FRAME_HDR_CRC: AddTabularText( "HDR-DDR CRC", value ); return;
        case I3C_FRAME_HDR_PREAMBLE: AddTabularText( "HDR-DDR preamble", value ); return;
        case I3C_FRAME_ERROR: AddTabularText( "I3C error", value ); return;
        default: AddTabularText( value ); return;
    }
#else
    (void)frame_index;
    (void)display_base;
#endif
}

void I3CAnalyzerResults::GeneratePacketTabularText( U64 /*packet_id*/, DisplayBase /*display_base*/ )
{
    ClearTabularText();
    AddTabularText( "I3C packet" );
}

void I3CAnalyzerResults::GenerateTransactionTabularText( U64 /*transaction_id*/, DisplayBase /*display_base*/ )
{
    ClearTabularText();
    AddTabularText( "I3C transaction" );
}
