// The user's language and region, and the conventions that usually go with
// them. Only the language, the region and the time zone are read from the
// system; the rest does not follow what the user changed there.
import { TurboModuleRegistry } from 'react-native';

const { locale: languageTag, timeZone } = TurboModuleRegistry.getEnforcing('RNGPUApplication').getConstants();

const [language, ...subtags] = languageTag.split('-');
const region = subtags.find((part) => /^([A-Z]{2}|\d{3})$/.test(part)) ?? null;

const has = (list, item) => list.split(' ').includes(item);

const DECIMAL_COMMA =
  'az be bg bs ca cs da de el es et eu fi fr gl hr hu hy id is it ka kk ky lt lv mk nb nl nn no pl pt ro ru sk sl sq sr sv tr uk uz vi';
const DECIMAL_POINT_REGIONS = 'CH DO GT HN LI MX NI PA PE PR SV US';
const SPACE_GROUPS = 'be bg cs et fi fr hu hy ka kk ky lt lv nb nn no pl ru sk sq sv uk uz';

const comma = has(DECIMAL_COMMA, language) && !has(DECIMAL_POINT_REGIONS, region);

const TWELVE_HOUR_REGIONS =
  'AE AL AU BD BH CA CO CY DO DZ EG ET GH GR HK HN IN IQ JO KR KW LB LY MY NZ OM PA PH PK PR QA SA SD SG SV SY TW US VE YE';

// Where a week does not start on Monday; 1 is Sunday.
const SUNDAY_REGIONS =
  'AG AS BD BR BS BT BW BZ CA CO DO ET GT GU HK HN ID IL IN JM JP KE KH KR LA MH MM MO MT MX MZ NI NP PA PE PH PK PR PT PY SA SG SV TH TT TW US VE VI WS YE ZA ZW';
const SATURDAY_REGIONS = 'AE AF BH DJ DZ EG IQ IR JO KW LY OM QA SD SY';

/** The first day of the week in a region: 1 is Sunday, 2 Monday, 7 Saturday. */
export function firstWeekdayOf(region) {
  return has(SUNDAY_REGIONS, region) ? 1 : has(SATURDAY_REGIONS, region) ? 7 : 2;
}

const CURRENCIES = {
  EUR: 'AD AT BE BG CY DE EE ES FI FR GR HR IE IT LT LU LV MC ME MT NL PT SI SK SM VA XK',
  USD: 'AS EC GU PR SV US VI',
  AED: 'AE', ARS: 'AR', AUD: 'AU', BDT: 'BD', BRL: 'BR', CAD: 'CA', CHF: 'CH LI', CLP: 'CL', CNY: 'CN',
  COP: 'CO', CRC: 'CR', CZK: 'CZ', DKK: 'DK', DZD: 'DZ', EGP: 'EG', GBP: 'GB', GEL: 'GE', GTQ: 'GT',
  HKD: 'HK', HUF: 'HU', IDR: 'ID', ILS: 'IL', INR: 'IN', ISK: 'IS', JOD: 'JO', JPY: 'JP', KES: 'KE',
  KRW: 'KR', KWD: 'KW', KZT: 'KZ', LKR: 'LK', MAD: 'MA', MXN: 'MX', MYR: 'MY', NGN: 'NG', NOK: 'NO',
  NZD: 'NZ', PEN: 'PE', PHP: 'PH', PKR: 'PK', PLN: 'PL', QAR: 'QA', RON: 'RO', RSD: 'RS', RUB: 'RU',
  SAR: 'SA', SEK: 'SE', SGD: 'SG', THB: 'TH', TND: 'TN', TRY: 'TR', TWD: 'TW', UAH: 'UA', UYU: 'UY',
  VND: 'VN', ZAR: 'ZA',
};

export const locale = {
  languageTag,
  language,
  script: subtags.find((part) => part.length === 4) ?? null,
  region,
  timeZone,
  isRTL: has('ar arc ckb dv fa he ks lrc mzn ps sd ug ur yi', language),
  decimalSeparator: comma ? ',' : '.',
  groupingSeparator: has(SPACE_GROUPS, language) || languageTag === 'pt-PT' ? '\u00a0' : comma ? '.' : ',',
  currency: Object.keys(CURRENCIES).find((code) => has(CURRENCIES[code], region)) ?? null,
  uses24HourClock: !has(TWELVE_HOUR_REGIONS, region) || languageTag === 'fr-CA',
  usesFahrenheit: has('BS BZ KY PR PW US', region),
  usesMetricSystem: !has('LR MM US', region),
  firstWeekday: firstWeekdayOf(region),
};
