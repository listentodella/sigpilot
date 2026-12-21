#include "I3CSimulationDataGenerator.h"

#include "I3CAnalyzerSettings.h"

I3CSimulationDataGenerator::I3CSimulationDataGenerator()
    : mSimulationSampleRateHz( 0 ), mSettings( nullptr )
{
}

I3CSimulationDataGenerator::~I3CSimulationDataGenerator()
{
}

void I3CSimulationDataGenerator::Initialize( U32 simulation_sample_rate, I3CAnalyzerSettings* settings )
{
    mSimulationSampleRateHz = simulation_sample_rate;
    mSettings = settings;
}

U32 I3CSimulationDataGenerator::GenerateSimulationData( U64 /*newest_sample_requested*/, U32 /*sample_rate*/,
                                                        SimulationChannelDescriptor** simulation_channels )
{
    // I3C has several electrical modes (SDR and HDR-DDR) and a simulator
    // would need to model target turn-around and open-drain arbitration. Do
    // not synthesize misleading traffic; Logic 2 will simply omit the
    // simulation channels until a dedicated generator is added.
    if( simulation_channels != nullptr )
        *simulation_channels = nullptr;
    return 0;
}

