#include "I3CAnalyzerSettings.h"

#include <AnalyzerHelpers.h>

#include <cstring>

I3CAnalyzerSettings::I3CAnalyzerSettings()
    : mSdaChannel( UNDEFINED_CHANNEL ),
      mSclChannel( UNDEFINED_CHANNEL ),
      mSclGlitchFilterNs( 0 ),
      mSdaGlitchFilterNs( 0 )
{
    mSdaChannelInterface.reset( new AnalyzerSettingInterfaceChannel() );
    mSdaChannelInterface->SetTitleAndTooltip( "SDA", "I3C serial data line" );
    mSdaChannelInterface->SetChannel( mSdaChannel );

    mSclChannelInterface.reset( new AnalyzerSettingInterfaceChannel() );
    mSclChannelInterface->SetTitleAndTooltip( "SCL", "I3C serial clock line" );
    mSclChannelInterface->SetChannel( mSclChannel );

    // A cheap probe can bounce, and every bounce looks like a clock edge, which
    // breaks byte framing. Keep each window well below the shortest real pulse:
    // for SCL that is the shortest half period, for SDA the shortest bit period,
    // which is why SDA can take roughly twice the value.
    mSclGlitchFilterInterface.reset( new AnalyzerSettingInterfaceInteger() );
    mSclGlitchFilterInterface->SetTitleAndTooltip(
        "SCL glitch filter (ns)",
        "Ignore SCL edge pairs closer together than this. Must stay well below the shortest "
        "SCL half period: 100 ns suits a bus up to a few MHz. 0 disables it." );
    mSclGlitchFilterInterface->SetMin( 0 );
    mSclGlitchFilterInterface->SetMax( 1000 );
    mSclGlitchFilterInterface->SetInteger( mSclGlitchFilterNs );

    mSdaGlitchFilterInterface.reset( new AnalyzerSettingInterfaceInteger() );
    mSdaGlitchFilterInterface->SetTitleAndTooltip(
        "SDA glitch filter (ns)",
        "Ignore SDA edge pairs closer together than this. SDA changes at most once per bit "
        "period, so this can be about twice the SCL value. 0 disables it." );
    mSdaGlitchFilterInterface->SetMin( 0 );
    mSdaGlitchFilterInterface->SetMax( 1000 );
    mSdaGlitchFilterInterface->SetInteger( mSdaGlitchFilterNs );

    AddInterface( mSdaChannelInterface.get() );
    AddInterface( mSclChannelInterface.get() );
    AddInterface( mSclGlitchFilterInterface.get() );
    AddInterface( mSdaGlitchFilterInterface.get() );

    AddExportOption( 0, "Export as text/csv file" );
    AddExportExtension( 0, "text", "txt" );
    AddExportExtension( 0, "csv", "csv" );

    ClearChannels();
    AddChannel( mSdaChannel, "SDA", false );
    AddChannel( mSclChannel, "SCL", false );
}

I3CAnalyzerSettings::~I3CAnalyzerSettings()
{
}

bool I3CAnalyzerSettings::SetSettingsFromInterfaces()
{
    if( mSdaChannelInterface->GetChannel() == mSclChannelInterface->GetChannel() )
    {
        SetErrorText( "SDA and SCL can't be assigned to the same input." );
        return false;
    }

    mSdaChannel = mSdaChannelInterface->GetChannel();
    mSclChannel = mSclChannelInterface->GetChannel();
    mSclGlitchFilterNs = static_cast< U32 >( mSclGlitchFilterInterface->GetInteger() );
    mSdaGlitchFilterNs = static_cast< U32 >( mSdaGlitchFilterInterface->GetInteger() );

    ClearChannels();
    AddChannel( mSdaChannel, "SDA", true );
    AddChannel( mSclChannel, "SCL", true );
    return true;
}

void I3CAnalyzerSettings::LoadSettings( const char* settings )
{
    SimpleArchive text_archive;
    text_archive.SetString( settings );

    const char* name_string = nullptr;
    text_archive >> &name_string;
    if( std::strcmp( name_string, "I3CAnalyzer" ) != 0 )
        AnalyzerHelpers::Assert( "I3CAnalyzer: settings belong to another analyzer" );

    text_archive >> mSdaChannel;
    text_archive >> mSclChannel;

    // The glitch filters were added after the first release. Settings saved by
    // an older build do not carry them, in which case the defaults stand.
    U32 scl_glitch_filter_ns = mSclGlitchFilterNs;
    if( text_archive >> scl_glitch_filter_ns )
        mSclGlitchFilterNs = scl_glitch_filter_ns;
    U32 sda_glitch_filter_ns = mSdaGlitchFilterNs;
    if( text_archive >> sda_glitch_filter_ns )
        mSdaGlitchFilterNs = sda_glitch_filter_ns;

    ClearChannels();
    AddChannel( mSdaChannel, "SDA", true );
    AddChannel( mSclChannel, "SCL", true );
    UpdateInterfacesFromSettings();
}

const char* I3CAnalyzerSettings::SaveSettings()
{
    SimpleArchive text_archive;
    text_archive << "I3CAnalyzer";
    text_archive << mSdaChannel;
    text_archive << mSclChannel;
    text_archive << mSclGlitchFilterNs;
    text_archive << mSdaGlitchFilterNs;
    return SetReturnString( text_archive.GetString() );
}

void I3CAnalyzerSettings::UpdateInterfacesFromSettings()
{
    mSdaChannelInterface->SetChannel( mSdaChannel );
    mSclChannelInterface->SetChannel( mSclChannel );
    mSclGlitchFilterInterface->SetInteger( mSclGlitchFilterNs );
    mSdaGlitchFilterInterface->SetInteger( mSdaGlitchFilterNs );
}

