#ifndef I3C_ANALYZER_SETTINGS_H
#define I3C_ANALYZER_SETTINGS_H

#include <AnalyzerSettings.h>
#include <AnalyzerTypes.h>

#include <memory>

class I3CAnalyzerSettings : public AnalyzerSettings
{
  public:
    I3CAnalyzerSettings();
    virtual ~I3CAnalyzerSettings();

    virtual bool SetSettingsFromInterfaces();
    virtual void LoadSettings( const char* settings );
    virtual const char* SaveSettings();

    void UpdateInterfacesFromSettings();

    Channel mSdaChannel;
    Channel mSclChannel;

    // Edge pairs closer together than these are treated as one bounce and
    // ignored. 0 disables the filter, which is the default so that a clean
    // capture is decoded exactly as before.
    //
    // SCL and SDA are separate because their limits differ: SCL must toggle
    // twice per bit period, while SDA changes at most once per bit period, so
    // SDA can tolerate a window about twice as wide.
    U32 mSclGlitchFilterNs;
    U32 mSdaGlitchFilterNs;

  protected:
    std::unique_ptr< AnalyzerSettingInterfaceChannel > mSdaChannelInterface;
    std::unique_ptr< AnalyzerSettingInterfaceChannel > mSclChannelInterface;
    std::unique_ptr< AnalyzerSettingInterfaceInteger > mSclGlitchFilterInterface;
    std::unique_ptr< AnalyzerSettingInterfaceInteger > mSdaGlitchFilterInterface;
};

#endif // I3C_ANALYZER_SETTINGS_H
