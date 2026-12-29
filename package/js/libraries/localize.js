// The native module of react-native-localize.
import { locale } from './locale';

export default {
  getCalendar: () => 'gregorian',
  getCountry: () => locale.region ?? 'US',
  getCurrencies: () => [locale.currency ?? 'USD'],
  getLocales: () => {
    const { language, script, isRTL } = locale;
    const countryCode = locale.region ?? 'US';
    const languageTag = [language, script, countryCode].filter(Boolean).join('-');
    return [{ languageCode: language, ...(script && { scriptCode: script }), countryCode, languageTag, isRTL }];
  },
  getNumberFormatSettings: () => ({
    decimalSeparator: locale.decimalSeparator,
    groupingSeparator: locale.groupingSeparator,
  }),
  getTemperatureUnit: () => (locale.usesFahrenheit ? 'fahrenheit' : 'celsius'),
  getTimeZone: () => locale.timeZone ?? 'Etc/UTC',
  uses24HourClock: () => locale.uses24HourClock,
  usesMetricSystem: () => locale.usesMetricSystem,
  usesAutoDateAndTime: () => null,
  usesAutoTimeZone: () => null,
  openAppLanguageSettings: async () => {
    throw new Error('A desktop app has no language settings of its own');
  },
};
