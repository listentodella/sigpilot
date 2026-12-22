#include "I3CAnalyzer.h"

#include "I3CAnalyzerSettings.h"

#include <AnalyzerChannelData.h>

#include <limits>

namespace
{
const U64 NO_SAMPLE = std::numeric_limits< U64 >::max();

// Converts a glitch filter width in nanoseconds to whole samples. Zero means the
// filter is off, which is also what a sample rate of zero would give.
U32 GlitchFilterSamples( U32 nanoseconds, U32 sample_rate_hz )
{
    if( nanoseconds == 0 || sample_rate_hz == 0 )
        return 0;
    const double samples = double( nanoseconds ) * 1e-9 * double( sample_rate_hz );
    return static_cast< U32 >( samples ) + 1;
}
}

I3CAnalyzer::I3CAnalyzer()
    : Analyzer2(),
      mSettings( new I3CAnalyzerSettings() ),
      mSda( nullptr ),
      mScl( nullptr ),
      mSimulationInitialized( false ),
      mSampleRateHz( 0 ),
      mSclSpikeSuppressionSamples( 0 ),
      mSdaSpikeSuppressionSamples( 0 ),
      mMode( MODE_SDR ),
      mSdrState( SDR_DATA ),
      mHdrState( HDR_PREAMBLE ),
      mSdrByte( 0 ),
      mSdrBitCount( 0 ),
      mHasPendingSdrBit( false ),
      mPendingSdrBitHigh( false ),
      mPendingSdrBitSample( 0 ),
      mTbitRisingSeen( false ),
      mTbitRisingSample( 0 ),
      mFirstByte( true ),
      mReadTransfer( false ),
      mCurrentAddress( 0 ),
      mSdrByteStart( 0 ),
      mAckRisingHigh( false ),
      mAckFallingHigh( false ),
      mRepeatedStart( false ),
      mIbiActive( false ),
      mIbiPayloadIndex( 0 ),
      mSynced( false ),
      mDaaStage( 0 ),
      mEntdaaByteCount( 0 ),
      mEntdaaPayload( false ),
      mCccActive( false ),
      mHdrAccumulator( 0 ),
      mHdrBitCount( 0 ),
      mHdrPreamble( 0 ),
      mHdrParity( 0 ),
      mHdrWordStart( 0 ),
      mHdrFirstWord( true ),
      mSpecialConditionDetectionState( 0 )
{
    SetAnalyzerSettings( mSettings.get() );
    UseFrameV2();
}

I3CAnalyzer::~I3CAnalyzer()
{
    KillThread();
}

void I3CAnalyzer::SetupResults()
{
    mResults.reset( new I3CAnalyzerResults( this, mSettings.get() ) );
    SetAnalyzerResults( mResults.get() );
    mResults->AddChannelBubblesWillAppearOn( mSettings->mSdaChannel );
}

void I3CAnalyzer::WorkerThread()
{
    mSampleRateHz = GetSampleRate();
    mSda = GetAnalyzerChannelData( mSettings->mSdaChannel );
    mScl = GetAnalyzerChannelData( mSettings->mSclChannel );

    // A cheap probe can bounce, and every bounce looks like a clock edge to an
    // analyzer, which destroys byte framing. The official UNI/O analyzer
    // suppresses 150 ns of the same thing; here the windows are settings,
    // because they have to stay below the shortest real pulse of the bus, and
    // SDA can take a wider one than SCL.
    mSclSpikeSuppressionSamples = GlitchFilterSamples( mSettings->mSclGlitchFilterNs, mSampleRateHz );
    mSdaSpikeSuppressionSamples = GlitchFilterSamples( mSettings->mSdaGlitchFilterNs, mSampleRateHz );

    mMode = MODE_SDR;
    ResetTransfer( false );

    BitState old_scl = mScl->GetBitState();
    BitState old_sda = mSda->GetBitState();

    for( ;; )
    {
        const bool scl_more = mScl->DoMoreTransitionsExistInCurrentData();
        const bool sda_more = mSda->DoMoreTransitionsExistInCurrentData();
        if( !scl_more && !sda_more )
            return;

        const U64 next_scl = scl_more ? mScl->GetSampleOfNextEdge() : NO_SAMPLE;
        const U64 next_sda = sda_more ? mSda->GetSampleOfNextEdge() : NO_SAMPLE;
        const U64 sample = next_scl < next_sda ? next_scl : next_sda;
        if( sample == NO_SAMPLE )
            return;

        mScl->AdvanceToAbsPosition( sample );
        mSda->AdvanceToAbsPosition( sample );
        AdvancePastSpikes( mScl, mSclSpikeSuppressionSamples );
        AdvancePastSpikes( mSda, mSdaSpikeSuppressionSamples );
        const BitState scl = mScl->GetBitState();
        const BitState sda = mSda->GetBitState();
        const bool scl_rising = old_scl == BIT_LOW && scl == BIT_HIGH;
        const bool scl_falling = old_scl == BIT_HIGH && scl == BIT_LOW;
        const bool sda_rising = old_sda == BIT_LOW && sda == BIT_HIGH;
        const bool sda_falling = old_sda == BIT_HIGH && sda == BIT_LOW;

        // HDR special conditions are encoded by SDA falling edges while SCL
        // is low. An optional setup edge is why both n and n+1 are accepted.
        bool special_condition = false;
        if( mMode == MODE_HDR_DDR )
        {
            if( sda_falling && scl == BIT_LOW )
                ++mSpecialConditionDetectionState;
            if( scl_rising )
            {
                const U8 count = mSpecialConditionDetectionState;
                if( count == 2 || count == 3 )
                {
                    EmitSpecialCondition( sample, I3C_FRAME_HDR_RESTART );
                    special_condition = true;
                }
                else if( count == 4 || count == 5 )
                {
                    EmitSpecialCondition( sample, I3C_FRAME_HDR_EXIT );
                    special_condition = true;
                }
                else if( count == 7 || count == 8 )
                {
                    EmitSpecialCondition( sample, I3C_FRAME_TARGET_RESET );
                    special_condition = true;
                }
                mSpecialConditionDetectionState = 0;
            }
        }

        const bool start = !scl_rising && !scl_falling && scl == BIT_HIGH && sda_falling;
        const bool stop = !scl_rising && !scl_falling && scl == BIT_HIGH && sda_rising;
        if( !special_condition )
            ProcessBusEvent( sample, scl, sda, old_sda, scl_rising, scl_falling, start, stop );

        old_scl = scl;
        old_sda = sda;
        ReportProgress( sample );
        CheckIfThreadShouldExit();
    }
}

void I3CAnalyzer::AdvancePastSpikes( AnalyzerChannelData* channel, U32 min_samples )
{
    if( min_samples <= 1 )
        return;

    // While another edge lands inside the window this is a bounce, so consume it
    // too. Consuming edges in pairs leaves the line at the level it settles to,
    // which is why the caller's old-to-new comparison then sees no transition.
    //
    // No marker is emitted for a suppressed edge: markers must be added in
    // increasing sample order, and one placed here would precede the marker the
    // main loop is about to add at the earlier edge sample. A bouncing capture
    // would also produce thousands of them.
    //
    // The iteration count is bounded: a window set wider than the real half
    // period would otherwise walk to the end of the capture and report nothing.
    const U32 max_edges = 32;
    for( U32 count = 0; count < max_edges; ++count )
    {
        if( !channel->WouldAdvancingCauseTransition( min_samples ) )
            return;
        channel->AdvanceToNextEdge();
    }
}

void I3CAnalyzer::ProcessBusEvent( U64 sample, BitState /*scl*/, BitState sda, BitState prev_sda,
                                   bool scl_rising, bool scl_falling, bool start, bool stop )
{
    if( mMode == MODE_HDR_DDR )
    {
        if( scl_rising || scl_falling )
            ProcessHdrEdge( sample, sda );
        return;
    }

    if( start )
    {
        // MIPI I3C Basic v1.2 §5.1.2.3.4: During an SDR Read's 9th clock
        // (T-bit), if the target drives SDA high (more data available), the
        // controller aborts the read by pulling SDA low while SCL is high
        // (producing a repeated START). Emit the completed 8-bit read byte
        // cleanly before starting the repeated START frame.
        if( mSdrState == SDR_TBIT && mTbitRisingSeen && !mFirstByte && mReadTransfer && mAckRisingHigh )
        {
            mAckFallingHigh = false;
            const U64 byte_end = sample > mSdrByteStart ? sample - 1 : sample;
            EmitSdrByte( byte_end );
        }
        EmitStart( sample, !mFirstByte || mDaaStage == 2 );
        return;
    }
    if( stop )
    {
        EmitStop( sample );
        return;
    }
    if( scl_rising )
        ProcessSdrRisingEdge( sample, sda );
    else if( scl_falling )
        ProcessSdrFallingEdge( sample, sda, prev_sda );
}

void I3CAnalyzer::ProcessSdrRisingEdge( U64 sample, BitState sda )
{
    mResults->AddMarker( sample, AnalyzerResults::UpArrow, mSettings->mSclChannel );

    if( mEntdaaPayload )
    {
        if( mSdrBitCount == 0 )
            mSdrByteStart = sample;
        mSdrByte = static_cast< U8 >( ( mSdrByte << 1 ) | ( sda == BIT_HIGH ? 1 : 0 ) );
        ++mSdrBitCount;
        if( mSdrBitCount == 8 )
            EmitEntdaaByte( sample );
        return;
    }

    if( mSdrState == SDR_TBIT )
    {
        mAckRisingHigh = sda == BIT_HIGH;
        mTbitRisingSeen = true;
        mTbitRisingSample = sample;
        return;
    }

    // Defer committing each SDR data bit until SCL falls. Every STOP and
    // repeated START raises SCL before SDA transitions, so an SCL rising edge
    // followed immediately by START/STOP is a bus-condition setup edge rather
    // than bit 0 of a new byte.
    mHasPendingSdrBit = true;
    mPendingSdrBitHigh = sda == BIT_HIGH;
    mPendingSdrBitSample = sample;
}

void I3CAnalyzer::ProcessSdrFallingEdge( U64 sample, BitState /*sda*/, BitState prev_sda )
{
    mResults->AddMarker( sample, AnalyzerResults::DownArrow, mSettings->mSclChannel );

    if( mEntdaaPayload )
        return; // ENTDAA payload bytes have no ninth T-bit.

    if( mSdrState == SDR_DATA )
    {
        if( !mHasPendingSdrBit )
            return;
        if( mSdrBitCount == 0 )
            mSdrByteStart = mPendingSdrBitSample;
        mSdrByte = static_cast< U8 >( ( mSdrByte << 1 ) | ( mPendingSdrBitHigh ? 1 : 0 ) );
        ++mSdrBitCount;
        mHasPendingSdrBit = false;
        if( mSdrBitCount == 8 )
        {
            mSdrState = SDR_TBIT;
            mTbitRisingSeen = false;
        }
        return;
    }

    if( mSdrState == SDR_TBIT && mTbitRisingSeen )
    {
        // Use the pre-edge SDA level: in push-pull SDR reads, the target
        // immediately drives the next byte's MSB on the 9th SCL falling edge,
        // so at high bus speeds (e.g., 4-12.5 MHz @ 100 MS/s) SDA can change
        // on the exact same sample as SCL falling. Sampling prev_sda reflects
        // whether SDA stayed HIGH through the SCL HIGH period rather than
        // misreading the next byte's MSB=0 as a Controller Abort.
        mAckFallingHigh = prev_sda == BIT_HIGH;
        EmitSdrByte( sample );
    }
}

void I3CAnalyzer::ProcessHdrEdge( U64 sample, BitState sda )
{
    mResults->AddMarker( sample, sda == BIT_HIGH ? AnalyzerResults::One : AnalyzerResults::Zero,
                         mSettings->mSdaChannel );
    if( mHdrBitCount == 0 )
        mHdrWordStart = sample;

    const U8 bit = sda == BIT_HIGH ? 1 : 0;
    if( mHdrState == HDR_PREAMBLE )
    {
        mHdrPreamble = static_cast< U8 >( ( mHdrPreamble << 1 ) | bit );
        ++mHdrBitCount;
        if( mHdrBitCount == 2 )
        {
            EmitHdrPreamble( sample );
            mHdrState = HDR_PAYLOAD;
            mHdrBitCount = 0;
            mHdrAccumulator = 0;
        }
        return;
    }

    if( mHdrState == HDR_PAYLOAD )
    {
        mHdrAccumulator = ( mHdrAccumulator << 1 ) | bit;
        ++mHdrBitCount;
        // A preamble of 01 denotes the short HDR-DDR CRC symbol after the
        // first command word. It contains eight payload bits and no parity.
        if( mHdrPreamble == 1 && !mHdrFirstWord && mHdrBitCount == 8 )
        {
            EmitHdrCrc( sample );
            ResetHdrWord();
        }
        else if( mHdrBitCount == 16 )
        {
            mHdrState = HDR_PARITY;
            mHdrBitCount = 0;
            mHdrParity = 0;
        }
        return;
    }

    mHdrParity = static_cast< U8 >( ( mHdrParity << 1 ) | bit );
    ++mHdrBitCount;
    if( mHdrBitCount == 2 )
    {
        EmitHdrWord( sample );
        ResetHdrWord();
    }
}

void I3CAnalyzer::EmitStart( U64 sample, bool repeated )
{
    CommitPacket();
    // A partial byte emitted at this same sample already claims it, and the SDK
    // requires frames to be added in order without sharing a sample: "if a
    // single clock edge ends one Frame, and starts a new Frame, then you'll need
    // to add one (+1) to the mStartingSampleInclusive of the second frame".
    const bool after_partial = mSdrBitCount != 0 || mSdrState == SDR_TBIT;
    if( after_partial )
        EmitPartialByte( sample, "repeated START before a complete SDR byte" );
    const U64 frame_start = after_partial ? sample + 1 : sample;

    // From here on the byte phase is known, because a START restarts the bit
    // count. Anything emitted before the first START or STOP is decoded against
    // a guessed phase and is flagged as desynchronised.
    mSynced = true;

    Frame frame;
    frame.mStartingSampleInclusive = frame_start;
    frame.mEndingSampleInclusive = frame_start + 1;
    frame.mData1 = 0;
    frame.mData2 = 0;
    frame.mType = repeated ? I3C_FRAME_RESTART : I3C_FRAME_START;
    frame.mFlags = 0;
    mResults->AddFrame( frame );
    mResults->AddMarker( sample, repeated ? AnalyzerResults::Square : AnalyzerResults::Start,
                         mSettings->mSdaChannel );
    FrameV2 frame_v2;
    mResults->AddFrameV2( frame_v2, repeated ? "restart" : "start", sample, frame_start + 1 );
    mResults->CommitResults();
    ResetTransfer( repeated );
    mRepeatedStart = repeated;
}

void I3CAnalyzer::EmitStop( U64 sample )
{
    const bool after_partial = mSdrBitCount != 0 || mSdrState == SDR_TBIT;
    if( after_partial )
        EmitPartialByte( sample, "STOP before a complete SDR byte" );
    const U64 frame_start = after_partial ? sample + 1 : sample;

    mSynced = true;

    Frame frame;
    frame.mStartingSampleInclusive = frame_start;
    frame.mEndingSampleInclusive = frame_start + 1;
    frame.mData1 = 0;
    frame.mData2 = 0;
    frame.mType = I3C_FRAME_STOP;
    frame.mFlags = 0;
    mResults->AddFrame( frame );
    mResults->AddMarker( sample, AnalyzerResults::Stop, mSettings->mSdaChannel );
    FrameV2 frame_v2;
    mResults->AddFrameV2( frame_v2, "stop", sample, frame_start + 1 );
    CommitPacket();
    mResults->CommitResults();
    ResetTransfer( false );
}

void I3CAnalyzer::EmitSpecialCondition( U64 sample, I3CFrameType type )
{
    Frame frame;
    frame.mStartingSampleInclusive = sample;
    frame.mEndingSampleInclusive = sample + 1;
    frame.mData1 = 0;
    frame.mData2 = 0;
    frame.mType = type;
    frame.mFlags = type == I3C_FRAME_TARGET_RESET ? DISPLAY_AS_ERROR_FLAG : 0;
    mResults->AddFrame( frame );

    FrameV2 frame_v2;
    const char* frame_type = "target_reset";
    // Target Reset is flagged as an error, so give it the error variant of the
    // X marker and leave the plain X for HDR entry and IBI requests.
    AnalyzerResults::MarkerType marker = AnalyzerResults::ErrorX;
    if( type == I3C_FRAME_HDR_RESTART )
    {
        frame_type = "hdr_restart";
        marker = AnalyzerResults::Start;
    }
    else if( type == I3C_FRAME_HDR_EXIT )
    {
        frame_type = "hdr_exit";
        marker = AnalyzerResults::Stop;
    }
    mResults->AddMarker( sample, marker, mSettings->mSdaChannel );
    mResults->AddFrameV2( frame_v2, frame_type, sample, sample + 1 );
    if( type == I3C_FRAME_HDR_RESTART )
    {
        CommitPacket();
        ResetHdrWord();
        mHdrFirstWord = true;
    }
    else
    {
        CommitPacket();
        mMode = MODE_SDR;
        ResetTransfer( false );
    }
    mResults->CommitResults();
}

void I3CAnalyzer::EmitSdrByte( U64 sample )
{
    const bool address = mFirstByte;
    const U8 value = mSdrByte;
    Frame frame;
    frame.mStartingSampleInclusive = mSdrByteStart;
    frame.mEndingSampleInclusive = sample;
    frame.mData1 = address ? value >> 1 : value;
    frame.mData2 = ( mAckRisingHigh ? 1 : 0 ) | ( mAckFallingHigh ? 2 : 0 );
    frame.mFlags = ( mAckRisingHigh ? I3C_FLAG_TBIT_RISING_HIGH : 0 ) |
                   ( mAckFallingHigh ? I3C_FLAG_TBIT_FALLING_HIGH : 0 );
    FrameV2 frame_v2;
    const char* frame_type = "data";
    const U64 tbit_sample =
        ( mTbitRisingSeen && mTbitRisingSample >= mSdrByteStart && mTbitRisingSample <= sample ) ? mTbitRisingSample
                                                                                                 : sample;

    if( address )
    {
        const U8 address_value = static_cast< U8 >( value >> 1 );
        mCurrentAddress = address_value;
        mReadTransfer = ( value & 1 ) != 0;
        if( mReadTransfer )
            frame.mFlags |= I3C_FLAG_READ;
        frame.mType = I3C_FRAME_ADDRESS;
        frame_type = "address";
        frame_v2.AddByte( "address", address_value );
        frame_v2.AddBoolean( "read", mReadTransfer );
        frame_v2.AddBoolean( "ack", !mAckRisingHigh );
        frame_v2.AddBoolean( "continue", !mAckFallingHigh );

        // Hot-Join Request. Section 4.3.5 step 1: the target issues an In-Band
        // Interrupt using the reserved Target Address 7'h02 driven with W after
        // a START. 7'h02 is reserved to I3C and the controller shall not use it
        // (Section 4.3.2.2.5), so unlike an IBI this detection is unambiguous.
        if( !mRepeatedStart && !mReadTransfer && address_value == 0x02 )
        {
            frame.mType = I3C_FRAME_HOT_JOIN;
            frame_type = "hot_join";
            frame_v2.AddBoolean( "hot_join", true );
            mResults->AddMarker( mSdrByteStart, AnalyzerResults::X, mSettings->mSdaChannel );
        }
        // In-Band Interrupt candidate. Section 4.3.2.2.1 makes an address header
        // following a plain START arbitrable: the controller and any target may
        // drive an address, and the loser stops driving. Section 4.3.2.2.4 makes
        // an address header following a repeated START push-pull, and forbids
        // targets from emitting into it, so a repeated START rules an IBI out
        // entirely. Section 4.3.2.2.3 adds that the controller normally starts a
        // frame with 7'h7E, so a different read address in an arbitrable header
        // means a target won it. The residual ambiguity is a controller private
        // read that itself used a plain START.
        else if( !mRepeatedStart && mReadTransfer && address_value != 0x7E )
        {
            frame.mType = I3C_FRAME_IBI;
            frame_type = "ibi";
            frame_v2.AddBoolean( "ibi_candidate", true );
            // Only an accepted IBI is followed by a Mandatory Data Byte, so the
            // payload tagging below is armed by the controller's ACK. A NACKed
            // request is a refusal, which is worth spotting while debugging.
            mIbiActive = !mAckRisingHigh;
            mIbiPayloadIndex = 0;
            if( !mIbiActive )
                frame.mFlags |= DISPLAY_AS_WARNING_FLAG;
            // Mark the outcome on the waveform. One and Zero are the largest
            // glyphs Logic 2 offers, 13x13 against 6x6 for X, so the result is
            // readable without opening the bubble.
            //
            // This is a status reading, not a bit reading, and it is therefore
            // deliberately inverted against the wire: an ACK is SDA driven low,
            // which as a bit value would be Zero. One means the controller
            // accepted the request.
            mResults->AddMarker( mSdrByteStart, mIbiActive ? AnalyzerResults::One : AnalyzerResults::Zero,
                                 mSettings->mSdaChannel );
        }

        if( mDaaStage == 2 && address_value == 0x7E && mReadTransfer && !mAckRisingHigh )
        {
            mEntdaaPayload = true;
            mEntdaaByteCount = 0;
            mDaaStage = 3;
        }
        else if( mDaaStage == 2 )
        {
            mDaaStage = 0;
        }
        if( address_value == 0x7E && !mReadTransfer && !mAckRisingHigh )
        {
            // A broadcast write is the first half of both ENTDAA and ENTHDR
            // command sequences. The following byte determines which one.
            mDaaStage = 1;
        }
        mCccActive = !mReadTransfer && !mAckRisingHigh;
        mFirstByte = false;
    }
    else
    {
        frame.mType = I3C_FRAME_DATA;
        if( mReadTransfer )
            frame.mFlags |= I3C_FLAG_READ;

        // A CCC is recognised by its byte value alone: I3C frames a Direct CCC
        // write exactly like a private write, so there is no in-band marker to
        // key off. Table 16 of I3C Basic v1.2 defines Broadcast CCCs in
        // 0x00-0x7F and Direct CCCs in 0x80-0xFE, but a private write may also
        // begin with any byte in those ranges. The tests below therefore cover
        // every CCC that Table 16 names individually -- Broadcast 0x00-0x2D and
        // Direct 0x80-0x9D -- and deliberately stop short of the vendor /
        // standards extension space (Broadcast 0x61-0x7F, Direct 0xE0-0xFE) so
        // that private writes are not mislabelled as CCCs.
        const bool broadcast_command = mCccActive && !mReadTransfer && mCurrentAddress == 0x7E &&
                                        ( mDaaStage == 1 || value <= 0x2F );
        const bool direct_command = mCccActive && !mReadTransfer && ( value & 0x80 ) != 0 &&
                                     ( value & 0x7F ) <= 0x1F;
        if( broadcast_command || direct_command )
        {
            frame.mType = I3C_FRAME_CCC;
            frame.mFlags |= broadcast_command ? I3C_FLAG_CCC_BROADCAST : 0;
            frame_type = "ccc";
            frame_v2.AddByte( "ccc", value );
            frame_v2.AddString( "name", I3CCommonCommandName( value ) );

            // The ninth bit of a controller-written word is odd parity
            // (Section 4.3.2.3.3) and a CCC code is such a word. This is the
            // same assumption the ENTDAA and ENTHDR checks below already rely on
            // when they require the T-bit to be low for 0x07 and 0x20.
            const bool ccc_parity_ok = I3CSdrWriteParityHigh( value ) == mAckRisingHigh;
            frame_v2.AddBoolean( "parity_ok", ccc_parity_ok );
            if( !ccc_parity_ok )
            {
                frame.mFlags |= I3C_FLAG_PARITY_ERROR | DISPLAY_AS_ERROR_FLAG;
                mResults->AddMarker( tbit_sample, AnalyzerResults::ErrorDot, mSettings->mSdaChannel );
            }
            else
            {
                mResults->AddMarker( tbit_sample,
                                     mAckRisingHigh ? AnalyzerResults::One : AnalyzerResults::Zero,
                                     mSettings->mSdaChannel );
            }

            // A code Table 16 does not name, or an HDR mode this analyzer cannot
            // decode, should be visible rather than passing silently.
            if( I3CCommonCommandClass( value ) != I3C_CCC_DEFINED )
            {
                frame.mFlags |= DISPLAY_AS_WARNING_FLAG;
                frame_v2.AddString( "warning", "CCC not defined in I3C Basic v1.2" );
            }
            else if( I3CCommandIsUnsupportedHdrMode( value ) )
            {
                frame.mFlags |= DISPLAY_AS_WARNING_FLAG;
                frame_v2.AddString( "warning", "HDR mode not decoded; SDR output is unreliable after this" );
            }

            if( mDaaStage == 1 && value == 0x07 && !mAckRisingHigh )
                mDaaStage = 2;
            if( ( value >= 0x20 && value <= 0x27 ) && !mAckRisingHigh )
            {
                // ENTHDR0 is HDR-DDR, the only HDR mode decoded here. The other
                // ENTHDR modes are identified and emitted but stay in SDR mode,
                // which is why they carry the warning above.
                if( value == 0x20 )
                {
                    mMode = MODE_HDR_DDR;
                    ResetHdrWord();
                    mHdrFirstWord = true;
                    // I3C has no I2C equivalent of an SDR-to-HDR transition, so
                    // mark it on the waveform.
                    mResults->AddMarker( sample, AnalyzerResults::X, mSettings->mSdaChannel );
                }
            }
        }
        else
        {
            if( mIbiActive )
            {
                // Everything the target returns between an accepted IBI header
                // and the next STOP or repeated START is IBI payload, and index
                // 0 is the Mandatory Data Byte. mData2 is reused for that index
                // here; the T-bit values remain available through mFlags.
                frame.mType = I3C_FRAME_IBI_PAYLOAD;
                frame_type = "ibi_payload";
                frame.mData2 = mIbiPayloadIndex;
                frame_v2.AddInteger( "ibi_payload_index", mIbiPayloadIndex );
                ++mIbiPayloadIndex;
            }
            frame_v2.AddByte( "data", value );

            // I3C Basic 4.3.2.3.3: the ninth bit of controller-written SDR data
            // is odd parity, XOR( Data[7:0], 1 ), held valid through the SCL High
            // period, which is exactly what mAckRisingHigh samples. Target
            // returned (read) data uses the ninth bit for End-of-Data instead, so
            // the check applies to writes only.
            if( !mReadTransfer )
            {
                const bool parity_ok = I3CSdrWriteParityHigh( value ) == mAckRisingHigh;
                frame_v2.AddBoolean( "parity_ok", parity_ok );
                if( !parity_ok )
                {
                    frame.mFlags |= I3C_FLAG_PARITY_ERROR | DISPLAY_AS_ERROR_FLAG;
                    mResults->AddMarker( tbit_sample, AnalyzerResults::ErrorDot, mSettings->mSdaChannel );
                }
                else
                {
                    mResults->AddMarker( tbit_sample,
                                         mAckRisingHigh ? AnalyzerResults::One : AnalyzerResults::Zero,
                                         mSettings->mSdaChannel );
                }
            }
            else
            {
                // MIPI I3C Basic v1.2 §5.1.2.3.4: During SDR Read / IBI payload,
                // the 9th bit (T-bit) is driven by the Target:
                // - Rising HIGH + Falling HIGH -> Target Continue (more data)
                // - Rising HIGH + Falling LOW  -> Controller Abort (Sr)
                // - Rising LOW                 -> Target End-of-Data
                AnalyzerResults::MarkerType tbit_marker = AnalyzerResults::Square;
                if( mAckRisingHigh )
                    tbit_marker = mAckFallingHigh ? AnalyzerResults::Dot : AnalyzerResults::X;
                mResults->AddMarker( tbit_sample, tbit_marker, mSettings->mSdaChannel );
            }
        }
        frame_v2.AddBoolean( "read", mReadTransfer );
        frame_v2.AddBoolean( "ack_rising", !mAckRisingHigh );
        frame_v2.AddBoolean( "ack_falling", !mAckFallingHigh );
        mCccActive = false;
    }

    if( !mSynced )
    {
        frame.mFlags |= DISPLAY_AS_WARNING_FLAG;
        frame_v2.AddBoolean( "desynchronised", true );
    }

    mResults->AddFrame( frame );
    mResults->AddFrameV2( frame_v2, frame_type, mSdrByteStart, sample );
    mResults->CommitResults();
    ResetSdrByte();
}

void I3CAnalyzer::EmitEntdaaByte( U64 sample )
{
    Frame frame;
    frame.mStartingSampleInclusive = mSdrByteStart;
    frame.mEndingSampleInclusive = sample;
    frame.mData1 = mSdrByte;
    frame.mData2 = mEntdaaByteCount;
    frame.mType = I3C_FRAME_ENTDAA;
    frame.mFlags = 0;
    FrameV2 frame_v2;
    frame_v2.AddByte( "data", mSdrByte );
    frame_v2.AddInteger( "payload_index", mEntdaaByteCount );
    mResults->AddFrame( frame );
    mResults->AddFrameV2( frame_v2, "entdaa", mSdrByteStart, sample );
    mResults->CommitResults();

    ++mEntdaaByteCount;
    ResetSdrByte();
    if( mEntdaaByteCount == 8 )
    {
        mEntdaaPayload = false;
        mDaaStage = 0;
        mFirstByte = true; // the controller's assigned address follows.
        mReadTransfer = false;
        mCccActive = false;
    }
}

void I3CAnalyzer::EmitHdrPreamble( U64 sample )
{
    Frame frame;
    frame.mStartingSampleInclusive = mHdrWordStart;
    frame.mEndingSampleInclusive = sample;
    frame.mData1 = mHdrPreamble;
    frame.mData2 = 0;
    frame.mType = I3C_FRAME_HDR_PREAMBLE;
    frame.mFlags = 0;
    FrameV2 frame_v2;
    frame_v2.AddByte( "preamble", mHdrPreamble );
    mResults->AddFrame( frame );
    mResults->AddFrameV2( frame_v2, "hdr_preamble", mHdrWordStart, sample );
    mResults->CommitResults();
}

void I3CAnalyzer::EmitHdrWord( U64 sample )
{
    Frame frame;
    frame.mStartingSampleInclusive = mHdrWordStart;
    frame.mEndingSampleInclusive = sample;
    frame.mData1 = mHdrAccumulator;
    frame.mData2 = ( static_cast< U64 >( mHdrPreamble ) << 2 ) | mHdrParity;
    frame.mType = mHdrFirstWord ? I3C_FRAME_HDR_COMMAND : I3C_FRAME_HDR_DATA;
    frame.mFlags = 0;
    FrameV2 frame_v2;
    frame_v2.AddInteger( "data", mHdrAccumulator );
    frame_v2.AddByte( "preamble", mHdrPreamble );
    frame_v2.AddByte( "parity", mHdrParity );
    if( mHdrFirstWord )
    {
        frame_v2.AddByte( "address", static_cast< U8 >( ( mHdrAccumulator >> 8 ) & 0x7F ) );
        frame_v2.AddBoolean( "read", ( mHdrAccumulator & 0x8000 ) != 0 );
    }
    mResults->AddFrame( frame );
    mResults->AddFrameV2( frame_v2, mHdrFirstWord ? "hdr_cmd" : "hdr_data", mHdrWordStart, sample );
    mResults->CommitResults();
    mHdrFirstWord = false;
}

void I3CAnalyzer::EmitHdrCrc( U64 sample )
{
    Frame frame;
    frame.mStartingSampleInclusive = mHdrWordStart;
    frame.mEndingSampleInclusive = sample;
    frame.mData1 = mHdrAccumulator;
    frame.mData2 = mHdrPreamble;
    frame.mType = I3C_FRAME_HDR_CRC;
    frame.mFlags = 0;
    FrameV2 frame_v2;
    frame_v2.AddByte( "preamble", mHdrPreamble );
    frame_v2.AddByte( "crc", static_cast< U8 >( mHdrAccumulator ) );
    mResults->AddFrame( frame );
    mResults->AddFrameV2( frame_v2, "hdr_crc", mHdrWordStart, sample );
    mResults->CommitResults();
}

void I3CAnalyzer::EmitPartialByte( U64 sample, const char* description )
{
    // mSdrByteStart is only set once the first bit of the byte has arrived, so a
    // byte with no bits yet has nothing to point at. Clamp to keep the frame
    // positive length, which the SDK requires.
    const U64 byte_start = mSdrByteStart < sample ? mSdrByteStart : ( sample > 0 ? sample - 1 : 0 );

    Frame frame;
    frame.mStartingSampleInclusive = byte_start;
    frame.mEndingSampleInclusive = sample > byte_start ? sample : byte_start + 1;
    frame.mData1 = mSdrByte;
    frame.mData2 = mSdrBitCount;
    frame.mType = I3C_FRAME_ERROR;
    // Before the first START or STOP the byte phase is a guess, so an incomplete
    // byte there is a decoder limitation rather than a protocol violation. After
    // that a STOP or repeated START landing mid-byte is a real anomaly.
    frame.mFlags = I3C_FLAG_PARTIAL | ( mSynced ? DISPLAY_AS_ERROR_FLAG : DISPLAY_AS_WARNING_FLAG );
    FrameV2 frame_v2;
    frame_v2.AddByte( "partial", mSdrByte );
    frame_v2.AddInteger( "bits", mSdrBitCount );
    frame_v2.AddString( "error", description );
    if( !mSynced )
        frame_v2.AddString( "note", "capture began part way through a transfer, so byte boundaries are guessed" );
    mResults->AddFrame( frame );
    mResults->AddFrameV2( frame_v2, "error", frame.mStartingSampleInclusive, frame.mEndingSampleInclusive );
    mResults->CommitResults();
    ResetSdrByte();
}

void I3CAnalyzer::ResetSdrByte()
{
    mSdrByte = 0;
    mSdrBitCount = 0;
    mHasPendingSdrBit = false;
    mPendingSdrBitHigh = false;
    mPendingSdrBitSample = 0;
    mTbitRisingSeen = false;
    mTbitRisingSample = 0;
    mSdrState = SDR_DATA;
    mSdrByteStart = 0;
    mAckRisingHigh = false;
    mAckFallingHigh = false;
}

void I3CAnalyzer::ResetHdrWord()
{
    mHdrState = HDR_PREAMBLE;
    mHdrAccumulator = 0;
    mHdrBitCount = 0;
    mHdrPreamble = 0;
    mHdrParity = 0;
    mHdrWordStart = 0;
}

void I3CAnalyzer::ResetTransfer( bool preserve_daa_sequence )
{
    const bool keep_daa = preserve_daa_sequence && mDaaStage == 2;
    ResetSdrByte();
    mFirstByte = true;
    mReadTransfer = false;
    mCurrentAddress = 0;
    mEntdaaPayload = false;
    mEntdaaByteCount = 0;
    mCccActive = false;
    mIbiActive = false;
    mIbiPayloadIndex = 0;
    mSpecialConditionDetectionState = 0;
    if( !keep_daa )
        mDaaStage = 0;
}

void I3CAnalyzer::CommitPacket()
{
    mResults->CommitPacketAndStartNewPacket();
}

U32 I3CAnalyzer::GenerateSimulationData( U64 newest_sample_requested, U32 sample_rate,
                                         SimulationChannelDescriptor** simulation_channels )
{
    if( !mSimulationInitialized )
    {
        mSimulationDataGenerator.Initialize( GetSimulationSampleRate(), mSettings.get() );
        mSimulationInitialized = true;
    }
    return mSimulationDataGenerator.GenerateSimulationData( newest_sample_requested, sample_rate, simulation_channels );
}

U32 I3CAnalyzer::GetMinimumSampleRateHz()
{
    // SDR can run at 12.5 MHz and HDR-DDR observes both SCL edges. This is a
    // conservative advisory value; Logic 2 may still analyze slower captures.
    return 20000000;
}

const char* I3CAnalyzer::GetAnalyzerName() const
{
    return "I3C";
}

bool I3CAnalyzer::NeedsRerun()
{
    return false;
}

extern "C" const char* __cdecl GetAnalyzerName()
{
    return "I3C";
}

extern "C" Analyzer* __cdecl CreateAnalyzer()
{
    return new I3CAnalyzer();
}

extern "C" void __cdecl DestroyAnalyzer( Analyzer* analyzer )
{
    delete analyzer;
}
