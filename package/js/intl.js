// JavaScript's `Intl`, and the methods of Date, Number and String that take
// a locale, evaluated after prelude.js and before the app. This file reads
// the options as ECMA-402 says; the formatting and the data of the locales
// are ICU4X's, in the shell (package/shell/src/native/intl), and so the same
// on every OS. A shell built without its `intl` feature has no Intl.
(function () {
  'use strict';
  const native = globalThis.__rngpuModule('RNGPUIntl');
  if (!native) return;

  // --- Locales ---------------------------------------------------------

  const systemLocale = native.getConstants().locale;
  const lookedUp = new Map();
  function lookUp(tag) {
    let found = lookedUp.get(tag);
    if (!found) {
      try {
        found = native.lookUp(tag);
      } catch (error) {
        throw new RangeError(error.message);
      }
      lookedUp.set(tag, found);
    }
    return found;
  }

  function getCanonicalLocales(locales) {
    if (locales === undefined) return [];
    if (locales === null) throw new TypeError('Cannot convert null to an object');
    const list = typeof locales === 'string' || locales instanceof Locale ? [locales] : Array.from(locales);
    return Array.from(new Set(list.map((tag) => {
      if (typeof tag !== 'string' && typeof tag !== 'object') throw new TypeError('Incorrect locale information provided');
      return lookUp(String(tag)).tag;
    })));
  }

  const supported = (locales) => getCanonicalLocales(locales).filter((tag) => lookUp(tag).known);

  function resolveLocale(locales) {
    return supported(locales)[0] || systemLocale;
  }

  // "de-u-nu-latn" -> { nu: 'latn' }
  function unicodeKeywords(tag) {
    const keywords = {};
    const parts = tag.split('-');
    let key;
    for (let i = parts.indexOf('u') + 1; i > 0 && i < parts.length && parts[i].length > 1; i++) {
      if (parts[i].length === 2) keywords[(key = parts[i])] = '';
      else if (key) keywords[key] += (keywords[key] && '-') + parts[i];
    }
    return keywords;
  }

  // The tag with these keywords; one that is undefined leaves the tag's own.
  function withKeywords(tag, values) {
    const at = tag.indexOf('-u-');
    const keywords = Object.assign(unicodeKeywords(tag), JSON.parse(JSON.stringify(values)));
    const names = Object.keys(keywords).sort();
    const base = at < 0 ? tag : tag.slice(0, at);
    return names.length ? base + '-u-' + names.map((name) => name + (keywords[name] && '-' + keywords[name])).join('-') : base;
  }

  // Intl.Locale without the likely subtags (maximize and minimize).
  function Locale(tag, options) {
    if (!(this instanceof Locale)) throw new TypeError("Constructor Intl.Locale requires 'new'");
    options = options || {};
    let name = lookUp(String(tag)).tag;
    name = withKeywords(name, {
      ca: options.calendar, nu: options.numberingSystem, hc: options.hourCycle, co: options.collation,
      kn: options.numeric === undefined ? undefined : options.numeric ? '' : 'false', kf: options.caseFirst,
    });
    const subtags = name.split('-u-')[0].split('-');
    const keywords = unicodeKeywords(name);
    const script = subtags.slice(1).find((part) => part.length === 4 && !/^\d/.test(part));
    const region = subtags.slice(1).find((part) => /^([A-Z]{2}|\d{3})$/.test(part));
    const language = options.language || subtags[0];
    this.baseName = [language, options.script || script, options.region || region].filter(Boolean).join('-');
    this.language = language;
    this.script = options.script || script;
    this.region = options.region || region;
    this.calendar = keywords.ca;
    this.numberingSystem = keywords.nu;
    this.hourCycle = keywords.hc;
    this.collation = keywords.co;
    this.caseFirst = keywords.kf;
    this.numeric = 'kn' in keywords && keywords.kn !== 'false';
    const extension = name.indexOf('-u-');
    const full = this.baseName + (extension < 0 ? '' : name.slice(extension));
    Object.defineProperty(this, 'toString', { value: () => full });
  }

  // --- Options ---------------------------------------------------------

  function option(options, name, values, fallback) {
    let value = options[name];
    if (value === undefined) return fallback;
    value = String(value);
    if (values && !values.includes(value)) throw new RangeError('Value ' + value + ' out of range for Intl options property ' + name);
    return value;
  }

  function numberOption(options, name, min, max, fallback) {
    let value = options[name];
    if (value === undefined) return fallback;
    value = Number(value);
    if (!(value >= min && value <= max)) throw new RangeError(name + ' value is out of range.');
    return Math.floor(value);
  }

  // SetNumberFormatDigitOptions, with the default counts of the fraction.
  function digitOptions(options, min, max) {
    const digits = { minimumIntegerDigits: numberOption(options, 'minimumIntegerDigits', 1, 21, 1) };
    let low = numberOption(options, 'minimumFractionDigits', 0, 100);
    let high = numberOption(options, 'maximumFractionDigits', 0, 100);
    const lowSignificant = numberOption(options, 'minimumSignificantDigits', 1, 21);
    const highSignificant = numberOption(options, 'maximumSignificantDigits', 1, 21);
    if (low === undefined) low = high === undefined ? min : Math.min(min, high);
    if (high === undefined) high = Math.max(max, low);
    if (low > high) throw new RangeError('maximumFractionDigits value is out of range.');
    digits.minimumFractionDigits = low;
    digits.maximumFractionDigits = high;
    if (lowSignificant !== undefined || highSignificant !== undefined) {
      digits.minimumSignificantDigits = lowSignificant === undefined ? 1 : lowSignificant;
      digits.maximumSignificantDigits = highSignificant === undefined ? 21 : highSignificant;
      if (digits.minimumSignificantDigits > digits.maximumSignificantDigits) {
        throw new RangeError('maximumSignificantDigits value is out of range.');
      }
    }
    return digits;
  }

  const DIGIT_OPTIONS = ['minimumFractionDigits', 'maximumFractionDigits', 'minimumSignificantDigits', 'maximumSignificantDigits'];

  // --- Classes ---------------------------------------------------------

  const join = (parts) => parts.map((part) => part.value).join('');

  // What the constructors keep: what the native side is asked with, and
  // what resolvedOptions() answers.
  const states = new WeakMap();
  function state(object, Class) {
    const found = states.get(object);
    if (!found || !(object instanceof Class)) throw new TypeError('Method called on incompatible receiver');
    return found;
  }

  // A constructor of Intl. `callable` ones work without `new`, as they
  // always have; `bound` is the method that is a getter of a bound function,
  // so that `array.map(new Intl.NumberFormat().format)` works.
  function define(name, resolve, methods, { callable = false, bound } = {}) {
    const Class = {
      [name]: function (locales, options) {
        if (!(this instanceof Class)) {
          if (callable) return new Class(locales, options);
          throw new TypeError('Constructor Intl.' + name + " requires 'new'");
        }
        if (options === null) throw new TypeError('Cannot convert null to an object');
        states.set(this, resolve(resolveLocale(locales), options === undefined ? {} : options));
      },
    }[name];
    const hidden = (value) => ({ value, writable: true, configurable: true });
    Object.keys(methods).forEach((key) => {
      const method = methods[key];
      const call = function (...args) { return method(state(this, Class), ...args); };
      Object.defineProperty(Class.prototype, key, key !== bound ? hidden(call) : {
        configurable: true,
        get: function () {
          const own = state(this, Class);
          if (!own.bound) own.bound = (...args) => method(own, ...args);
          return own.bound;
        },
      });
    });
    Object.defineProperty(Class.prototype, 'resolvedOptions', hidden(function () {
      return Object.assign({}, state(this, Class).resolved);
    }));
    Object.defineProperty(Class.prototype, Symbol.toStringTag, { value: 'Intl.' + name, configurable: true });
    Object.defineProperty(Class, 'supportedLocalesOf', hidden((locales) => supported(locales)));
    return Class;
  }

  // Currencies whose amounts do not have two decimals (ISO 4217).
  const CURRENCY_DIGITS = { CLF: 4, UYW: 4 };
  'BIF CLP DJF GNF ISK JPY KMF KRW PYG RWF UGX UYI VND VUV XAF XOF XPF'.split(' ').forEach((code) => { CURRENCY_DIGITS[code] = 0; });
  'BHD IQD JOD KWD LYD OMR TND'.split(' ').forEach((code) => { CURRENCY_DIGITS[code] = 3; });

  function resolveNumberFormat(locale, options) {
    const numberingSystem = option(options, 'numberingSystem') || unicodeKeywords(locale).nu;
    const style = option(options, 'style', ['decimal', 'percent', 'currency'], 'decimal');
    const resolved = { locale, numberingSystem: numberingSystem || 'latn', style };
    let digits = style === 'percent' ? [0, 0] : [0, 3];
    if (style === 'currency') {
      const currency = option(options, 'currency');
      if (currency === undefined) throw new TypeError('Currency code is required with currency style.');
      if (!/^[A-Za-z]{3}$/.test(currency)) throw new RangeError('Invalid currency code : ' + currency);
      resolved.currency = currency.toUpperCase();
      resolved.currencyDisplay = option(options, 'currencyDisplay', ['code', 'symbol', 'narrowSymbol', 'name'], 'symbol');
      resolved.currencySign = option(options, 'currencySign', ['standard', 'accounting'], 'standard');
      const count = resolved.currency in CURRENCY_DIGITS ? CURRENCY_DIGITS[resolved.currency] : 2;
      digits = [count, count];
    }
    // The two that are left out of phones too write as 'standard'.
    const notation = option(options, 'notation', ['standard', 'scientific', 'engineering', 'compact'], 'standard');
    const compact = notation === 'compact';
    const rounded = digitOptions(options, compact ? 0 : digits[0], compact ? 0 : digits[1]);
    Object.assign(resolved, rounded);
    const grouping = options.useGrouping;
    resolved.useGrouping = grouping === undefined || grouping === 'true' || grouping === 'false'
      ? (compact ? 'min2' : 'auto')
      : grouping === true ? 'always' : !grouping ? false : option(options, 'useGrouping', ['min2', 'auto', 'always']);
    resolved.notation = notation;
    if (compact) resolved.compactDisplay = option(options, 'compactDisplay', ['short', 'long'], 'short');
    resolved.signDisplay = option(options, 'signDisplay', ['auto', 'never', 'always', 'exceptZero', 'negative'], 'auto');
    return {
      resolved,
      config: Object.assign({}, resolved, {
        locale: withKeywords(locale, { nu: numberingSystem }),
        useGrouping: String(resolved.useGrouping),
        digits: compact && DIGIT_OPTIONS.every((name) => options[name] === undefined) ? null : rounded,
      }),
    };
  }

  // What the native side reads: strings keep every digit and -0.
  function numeral(value) {
    if (typeof value === 'bigint') return String(value);
    if (typeof value === 'string' && /^\s*[-+]?\d+(\.\d*)?\s*$/.test(value)) return value.trim().replace(/^\+|\.$/g, '');
    value = Number(value);
    return Object.is(value, -0) ? '-0' : String(value).replace('e+', 'e');
  }

  const numberParts = (own, value) => native.number(own.config, numeral(value));
  const range = (a, b) => (a === b ? '~' + a : a + '\u2013' + b);
  const NumberFormat = define('NumberFormat', resolveNumberFormat, {
    format: (own, value) => join(numberParts(own, value)),
    formatToParts: numberParts,
    formatRange: (own, start, end) => range(join(numberParts(own, start)), join(numberParts(own, end))),
  }, { callable: true, bound: 'format' });

  const PluralRules = define('PluralRules', (locale, options) => {
    const type = option(options, 'type', ['cardinal', 'ordinal'], 'cardinal');
    const digits = digitOptions(options, 0, 3);
    const config = { locale, type, digits };
    return { config, resolved: Object.assign({ locale, type }, digits, { pluralCategories: native.pluralCategories(config) }) };
  }, {
    select: (own, value) => native.plural(own.config, numeral(value)),
  });

  // --- Dates -----------------------------------------------------------

  const timeZones = new Map();
  function resolveTimeZone(name) {
    if (!timeZones.has(name)) timeZones.set(name, native.timeZone(name));
    const zone = timeZones.get(name);
    if (!zone) throw new RangeError('Invalid time zone specified: ' + name);
    return zone;
  }
  let systemTimeZone;
  function defaultTimeZone() {
    if (!systemTimeZone) {
      const { timeZone } = globalThis.__rngpuModule('RNGPUApplication').getConstants();
      systemTimeZone = (timeZone && native.timeZone(timeZone)) || 'UTC';
    }
    return systemTimeZone;
  }

  const WORDS = ['narrow', 'short', 'long'];
  const DIGITS = ['2-digit', 'numeric'];
  const DATE_FIELDS = { weekday: WORDS, year: DIGITS, month: DIGITS.concat(WORDS), day: DIGITS };
  const TIME_FIELDS = { dayPeriod: WORDS, hour: DIGITS, minute: DIGITS, second: DIGITS };
  const ZONE_NAMES = ['short', 'long', 'shortOffset', 'longOffset', 'shortGeneric', 'longGeneric'];
  const STYLES = ['full', 'long', 'medium', 'short'];

  // `required` and `defaults` as in the specification's ToDateTimeOptions:
  // which kind of field the caller needs, and what to add without one.
  function resolveDateTimeFormat(locale, options, required = 'any', defaults = 'date') {
    const calendar = option(options, 'calendar');
    const numberingSystem = option(options, 'numberingSystem');
    const keywords = unicodeKeywords(locale);
    const zone = options.timeZone;
    const resolved = {
      locale,
      calendar: calendar || keywords.ca || 'gregory',
      numberingSystem: numberingSystem || keywords.nu || 'latn',
      timeZone: zone === undefined ? defaultTimeZone() : resolveTimeZone(String(zone)),
    };
    const fields = {};
    const read = (names) => Object.keys(names).filter((name) => {
      const value = option(options, name, names[name]);
      if (value !== undefined) fields[name] = value;
      return value !== undefined;
    }).length > 0;
    const hasDate = read(DATE_FIELDS);
    let hasTime = read(TIME_FIELDS);
    const fraction = numberOption(options, 'fractionalSecondDigits', 1, 3);
    if (fraction !== undefined) {
      fields.fractionalSecondDigits = fraction;
      hasTime = true;
    }
    read({ era: WORDS, timeZoneName: ZONE_NAMES });
    const dateStyle = option(options, 'dateStyle', STYLES);
    const timeStyle = option(options, 'timeStyle', STYLES);
    if (dateStyle || timeStyle) {
      if (Object.keys(fields).length) throw new TypeError("Can't set option " + Object.keys(fields)[0] + ' when ' + (dateStyle ? 'dateStyle' : 'timeStyle') + ' is used');
      if ((required === 'date' && timeStyle) || (required === 'time' && dateStyle)) {
        throw new TypeError('Invalid option : ' + (required === 'date' ? 'timeStyle' : 'dateStyle'));
      }
      if (dateStyle) fields.dateStyle = dateStyle;
      if (timeStyle) fields.timeStyle = timeStyle;
    } else if (!(required !== 'time' && hasDate) && !(required !== 'date' && hasTime)) {
      if (defaults !== 'time') Object.assign(fields, { year: 'numeric', month: 'numeric', day: 'numeric' });
      if (defaults !== 'date') Object.assign(fields, { hour: 'numeric', minute: '2-digit', second: '2-digit' });
    }
    const hour12 = options.hour12;
    const hourCycle = hour12 !== undefined
      ? (hour12 ? 'h12' : 'h23')
      : option(options, 'hourCycle', ['h11', 'h12', 'h23', 'h24'], keywords.hc);
    const config = Object.assign({
      locale: withKeywords(locale, { ca: calendar, nu: numberingSystem }),
      timeZone: resolved.timeZone,
      hourCycle,
    }, fields);
    if (fields.hour || fields.timeStyle) {
      const probe = { locale: config.locale, timeZone: 'UTC', hourCycle, hour: 'numeric' };
      resolved.hourCycle = hourCycle || (native.dateTime(probe, 0).some((part) => part.type === 'dayPeriod') ? 'h12' : 'h23');
      resolved.hour12 = resolved.hourCycle === 'h11' || resolved.hourCycle === 'h12';
    }
    return { config, resolved: Object.assign(resolved, fields) };
  }

  function dateParts(own, date) {
    const ms = date === undefined ? Date.now() : Number(date);
    if (!(Math.abs(ms) <= 8.64e15)) throw new RangeError('Invalid time value');
    return native.dateTime(own.config, ms);
  }
  const DateTimeFormat = define('DateTimeFormat', (locale, options) => resolveDateTimeFormat(locale, options), {
    format: (own, date) => join(dateParts(own, date)),
    formatToParts: dateParts,
    formatRange: (own, start, end) => {
      const first = join(dateParts(own, start));
      const last = join(dateParts(own, end));
      return first === last ? first : first + ' \u2013 ' + last;
    },
  }, { callable: true, bound: 'format' });

  const RelativeTimeFormat = define('RelativeTimeFormat', (locale, options) => {
    const style = option(options, 'style', ['long', 'short', 'narrow'], 'long');
    const numeric = option(options, 'numeric', ['always', 'auto'], 'always');
    return { config: { locale, style, numeric }, resolved: { locale, style, numeric, numberingSystem: 'latn' } };
  }, {
    format: (own, value, unit) => join(relativeParts(own, value, unit)),
    formatToParts: (own, value, unit) => relativeParts(own, value, unit),
  });
  function relativeParts(own, value, unit) {
    unit = String(unit).replace(/s$/, '');
    if (!['second', 'minute', 'hour', 'day', 'week', 'month', 'quarter', 'year'].includes(unit)) {
      throw new RangeError('Invalid unit argument for format(): ' + unit);
    }
    if (!Number.isFinite(Number(value))) throw new RangeError('Invalid number argument for format()');
    return native.relativeTime(Object.assign({ unit }, own.config), numeral(value))
      .map((part) => (part.type === 'literal' ? part : Object.assign({ unit }, part)));
  }

  // --- Lists and sorting -----------------------------------------------

  const listParts = (own, list) => {
    const items = list === undefined ? [] : Array.from(list);
    if (items.some((item) => typeof item !== 'string')) throw new TypeError('Iterable yielded a value which is not a string');
    return items.length ? native.list(own.config, items) : [];
  };
  const ListFormat = define('ListFormat', (locale, options) => {
    const type = option(options, 'type', ['conjunction', 'disjunction', 'unit'], 'conjunction');
    const style = option(options, 'style', ['long', 'short', 'narrow'], 'long');
    return { config: { locale, type, style }, resolved: { locale, type, style } };
  }, {
    format: (own, list) => join(listParts(own, list)),
    formatToParts: listParts,
  });

  const localeCompare = String.prototype.localeCompare;
  const Collator = define('Collator', (locale, options) => {
    const keywords = unicodeKeywords(locale);
    const resolved = {
      locale,
      usage: option(options, 'usage', ['sort', 'search'], 'sort'),
      sensitivity: option(options, 'sensitivity', ['base', 'accent', 'case', 'variant'], 'variant'),
      ignorePunctuation: Boolean(options.ignorePunctuation),
      collation: keywords.co || 'default',
      numeric: options.numeric === undefined ? 'kn' in keywords && keywords.kn !== 'false' : Boolean(options.numeric),
      caseFirst: option(options, 'caseFirst', ['upper', 'lower', 'false'], keywords.kf || 'false'),
    };
    // Hermes's own comparison is this one without its options, and has no
    // call across to pay for, which a long sort notices.
    const plain = locale === systemLocale && resolved.sensitivity === 'variant' && !resolved.ignorePunctuation &&
      !resolved.numeric && resolved.caseFirst === 'false';
    return { config: resolved, resolved, plain };
  }, {
    compare: (own, a, b) => (own.plain ? localeCompare.call(String(a), String(b)) : native.compare(own.config, String(a), String(b))),
  }, { callable: true, bound: 'compare' });

  // --- Globals ---------------------------------------------------------

  const Intl = {};
  Object.defineProperty(Intl, Symbol.toStringTag, { value: 'Intl', configurable: true });
  const classes = { Collator, DateTimeFormat, ListFormat, Locale, NumberFormat, PluralRules, RelativeTimeFormat, getCanonicalLocales };
  Object.keys(classes).forEach((name) => {
    Object.defineProperty(Intl, name, { value: classes[name], writable: true, configurable: true });
  });
  Object.defineProperty(globalThis, 'Intl', { value: Intl, writable: true, configurable: true });

  function method(Class, name, value) {
    Object.defineProperty(Class.prototype, name, { value, writable: true, configurable: true });
  }
  method(Number, 'toLocaleString', function (locales, options) {
    return new NumberFormat(locales, options).format(Number(this));
  });
  if (typeof BigInt === 'function') {
    method(BigInt, 'toLocaleString', function (locales, options) {
      return new NumberFormat(locales, options).format(this.valueOf());
    });
  }
  const dateMethod = (name, required, defaults) => method(Date, name, function (locales, options) {
    const ms = this.getTime();
    if (Number.isNaN(ms)) return 'Invalid Date';
    return join(dateParts(resolveDateTimeFormat(resolveLocale(locales), options || {}, required, defaults), ms));
  });
  dateMethod('toLocaleString', 'any', 'all');
  dateMethod('toLocaleDateString', 'date', 'date');
  dateMethod('toLocaleTimeString', 'time', 'time');
  method(String, 'localeCompare', function (that, locales, options) {
    if (locales === undefined && options === undefined) return localeCompare.call(this, that);
    return new Collator(locales, options).compare(this, that);
  });
})();
