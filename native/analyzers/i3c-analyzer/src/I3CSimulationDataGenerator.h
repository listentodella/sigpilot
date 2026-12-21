#ifndef I3C_SIMULATION_DATA_GENERATOR_H
#define I3C_SIMULATION_DATA_GENERATOR_H

#include <AnalyzerTypes.h>
#include <SimulationChannelDescriptor.h>

class I3CAnalyzerSettings;

class I3CSimulationDataGenerator
{
  public:
    I3CSimulationDataGenerator();
    ~I3CSimulationDataGenerator();

    void Initialize( U32 simulation_sample_rate, I3CAnalyzerSettings* settings );
    U32 GenerateSimulationData( U64 newest_sample_requested, U32 sample_rate,
                                SimulationChannelDescriptor** simulation_channels );

  private:
    U32 mSimulationSampleRateHz;
    I3CAnalyzerSettings* mSettings;
};

#endif // I3C_SIMULATION_DATA_GENERATOR_H

