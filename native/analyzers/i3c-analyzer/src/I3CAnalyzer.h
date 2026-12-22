#ifndef I3C_ANALYZER_H
#define I3C_ANALYZER_H

#include <Analyzer.h>

#include "I3CAnalyzerResults.h"
#include "I3CSimulationDataGenerator.h"

#include <memory>

class I3CAnalyzerSettings;

class I3CAnalyzer : public Analyzer2
{
  public:
    I3CAnalyzer();
    virtual ~I3CAnalyzer();

    virtual void SetupResults();
    virtual void WorkerThread();
    virtual U32 GenerateSimulationData( U64 newest_sample_requested, U32 sample_rate,
                                        SimulationChannelDescriptor** simulation_channels );
    virtual U32 GetMinimumSampleRateHz();
    virtual const char* GetAnalyzerName() const;
    virtual bool NeedsRerun();

  private:
    enum BusMode
    {
        MODE_SDR,
        MODE_HDR_DDR
    };

    enum SdrState
    {
        SDR_DATA,
        SDR_TBIT
    };

    enum HdrState
    {
        HDR_PREAMBLE,
        HDR_PAYLOAD,
        HDR_PARITY
    };

    void ProcessBusEvent( U64 sample, BitState scl, BitState sda, BitState prev_sda,
                          bool scl_rising, bool scl_falling, bool start, bool stop );
    void ProcessSdrRisingEdge( U64 sample, BitState sda );
    void ProcessSdrFallingEdge( U64 sample, BitState sda, BitState prev_sda );
    void ProcessHdrEdge( U64 sample, BitState sda );

    void EmitStart( U64 sample, bool repeated );
    void EmitStop( U64 sample );
    void EmitSpecialCondition( U64 sample, I3CFrameType type );
    void EmitSdrByte( U64 sample );
    void EmitEntdaaByte( U64 sample );
    void EmitHdrPreamble( U64 sample );
    void EmitHdrWord( U64 sample );
    void EmitHdrCrc( U64 sample );
    void EmitPartialByte( U64 sample, const char* description );

    void ResetSdrByte();
    void ResetHdrWord();
    void ResetTransfer( bool preserve_daa_sequence );
    void CommitPacket();

    // Consumes an edge pair that is closer together than the given window,
    // leaving the line at the level it settles to. A bounce would otherwise be
    // seen as a clock edge and destroy byte framing.
    void AdvancePastSpikes( AnalyzerChannelData* channel, U32 min_samples );

    std::unique_ptr< I3CAnalyzerSettings > mSettings;
    std::unique_ptr< I3CAnalyzerResults > mResults;
    AnalyzerChannelData* mSda;
    AnalyzerChannelData* mScl;

    I3CSimulationDataGenerator mSimulationDataGenerator;
    bool mSimulationInitialized;
    U32 mSampleRateHz;
    U32 mSclSpikeSuppressionSamples;
    U32 mSdaSpikeSuppressionSamples;

    BusMode mMode;
    SdrState mSdrState;
    HdrState mHdrState;

    U8 mSdrByte;
    U8 mSdrBitCount;
    bool mHasPendingSdrBit;
    bool mPendingSdrBitHigh;
    U64 mPendingSdrBitSample;
    bool mTbitRisingSeen;
    U64 mTbitRisingSample;
    bool mFirstByte;
    bool mReadTransfer;
    U8 mCurrentAddress;
    U64 mSdrByteStart;
    bool mAckRisingHigh;
    bool mAckFallingHigh;

    // In-Band Interrupt tracking. A target only emits its address into an IBI
    // header after a plain START, so that is the detection rule; see the comment
    // in EmitSdrByte for why it cannot be conclusive.
    bool mRepeatedStart;
    bool mIbiActive;
    U8 mIbiPayloadIndex;

    // False until the first START or STOP is seen. A capture that begins part
    // way through a transfer gives the analyzer no byte boundary to work from,
    // so it guesses the phase and every frame emitted before the first START or
    // STOP is unreliable. Those frames are flagged rather than silently shown.
    bool mSynced;

    // ENTDAA sequence: broadcast address -> ENTDAA CCC -> repeated start ->
    // broadcast read address -> eight bytes without a T-bit.
    U8 mDaaStage;
    U8 mEntdaaByteCount;
    bool mEntdaaPayload;
    bool mCccActive;

    U32 mHdrAccumulator;
    U8 mHdrBitCount;
    U8 mHdrPreamble;
    U8 mHdrParity;
    U64 mHdrWordStart;
    bool mHdrFirstWord;

    // The HDR restart/exit/target-reset patterns are encoded as 2/4/7 SDA
    // falling edges while SCL is low (with an optional setup edge).
    U8 mSpecialConditionDetectionState;
};

extern "C" ANALYZER_EXPORT const char* __cdecl GetAnalyzerName();
extern "C" ANALYZER_EXPORT Analyzer* __cdecl CreateAnalyzer();
extern "C" ANALYZER_EXPORT void __cdecl DestroyAnalyzer( Analyzer* analyzer );

#endif // I3C_ANALYZER_H
