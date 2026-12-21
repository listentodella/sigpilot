#ifndef I3C_ANALYZER_RESULTS_H
#define I3C_ANALYZER_RESULTS_H

#include <AnalyzerResults.h>

enum I3CFrameType
{
    I3C_FRAME_START = 1,
    I3C_FRAME_RESTART,
    I3C_FRAME_STOP,
    I3C_FRAME_ADDRESS,
    I3C_FRAME_IBI,
    I3C_FRAME_IBI_PAYLOAD,
    I3C_FRAME_HOT_JOIN,
    I3C_FRAME_DATA,
    I3C_FRAME_CCC,
    I3C_FRAME_ENTDAA,
    I3C_FRAME_HDR_PREAMBLE,
    I3C_FRAME_HDR_COMMAND,
    I3C_FRAME_HDR_DATA,
    I3C_FRAME_HDR_CRC,
    I3C_FRAME_HDR_RESTART,
    I3C_FRAME_HDR_EXIT,
    I3C_FRAME_TARGET_RESET,
    I3C_FRAME_ERROR
};

// Frame flags are intentionally kept within U8, which is the width exposed by
// the legacy Saleae Frame structure.
enum I3CFrameFlags
{
    I3C_FLAG_READ = 1 << 0,
    I3C_FLAG_TBIT_RISING_HIGH = 1 << 1,
    I3C_FLAG_TBIT_FALLING_HIGH = 1 << 2,
    I3C_FLAG_PARITY_ERROR = 1 << 3,
    I3C_FLAG_PARTIAL = 1 << 4,
    I3C_FLAG_CCC_BROADCAST = 1 << 5
};

class I3CAnalyzer;
class I3CAnalyzerSettings;

class I3CAnalyzerResults : public AnalyzerResults
{
  public:
    I3CAnalyzerResults( I3CAnalyzer* analyzer, I3CAnalyzerSettings* settings );
    virtual ~I3CAnalyzerResults();

    virtual void GenerateBubbleText( U64 frame_index, Channel& channel, DisplayBase display_base );
    virtual void GenerateExportFile( const char* file, DisplayBase display_base, U32 export_type_user_id );
    virtual void GenerateFrameTabularText( U64 frame_index, DisplayBase display_base );
    virtual void GeneratePacketTabularText( U64 packet_id, DisplayBase display_base );
    virtual void GenerateTransactionTabularText( U64 transaction_id, DisplayBase display_base );

  protected:
    I3CAnalyzerSettings* mSettings;
    I3CAnalyzer* mAnalyzer;
};

const char* I3CCommonCommandName( U8 command );

// Table 16 classification of a CCC byte. I3C_CCC_DEFINED means Table 16 names
// the code individually; the other two mean it falls in a range Table 16 leaves
// to a MIPI working group or to vendor / standards extension.
enum I3CCommandClass
{
    I3C_CCC_DEFINED,
    I3C_CCC_RESERVED,
    I3C_CCC_VENDOR
};

I3CCommandClass I3CCommonCommandClass( U8 command );

// One-line purpose for a CCC, or "" when Table 16 gives none for that code.
const char* I3CCommonCommandPurpose( U8 command );

// True for ENTHDR1-ENTHDR7. Only HDR-DDR (ENTHDR0) is decoded, so after one of
// these the analyzer keeps reading the bus as SDR and its output is unreliable.
bool I3CCommandIsUnsupportedHdrMode( U8 command );

// I3C Basic 4.3.2.3.3: the ninth bit of controller-written SDR data is odd
// parity, defined there as XOR( Data[7:0], 1 ). Returns true when that bit is 1.
bool I3CSdrWriteParityHigh( U8 data );

// Human readable name for the Interrupt Group Identifier of a Mandatory Data
// Byte, i.e. MDB[7:5], using the ranges in Table 14.
const char* I3CMdbGroupName( U8 mdb );

#endif // I3C_ANALYZER_RESULTS_H

