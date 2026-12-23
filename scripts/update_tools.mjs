// Regenerates data/tools.json from airport-data-js, so names and schemas do not drift.
// Usage: node scripts/update_tools.mjs <path to airport-data-js/src/tools.ts>
// Needs Node 22.18 or later, which runs TypeScript files directly.
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

// Functions this library does not have.
const NOT_PORTED = new Set([
    'getAirportByFaaCode',
    'getAirportByAnyCode',
    'distanceAndBearing',
    'convertAirportTime',
]);

const { airportTools } = await import(pathToFileURL(resolve(process.argv[2])).href);
const tools = airportTools.filter(tool => !NOT_PORTED.has(tool.name)).map(tool => structuredClone(tool));
const find = name => tools.find(tool => tool.name === name);

// Searches in other scripts are not supported here.
find('search').description = find('search').description.replace(/ City and airport names in other scripts.*$/, '');

// The library's limits, which airport-data-js only mentions in the descriptions.
for (const name of ['searchByName', 'getAutocompleteSuggestions']) {
    Object.assign(find(name).parameters.properties.query, { minLength: 2, maxLength: 100 });
}

// Times are formatted with a strftime pattern, not Intl options.
const format = find('formatAirportTime');
format.description = "Format a moment as a human-readable string in the airport's local time zone.";
for (const key of ['locale', 'dateStyle', 'timeStyle']) delete format.parameters.properties[key];
format.parameters.properties.format = {
    type: 'string',
    description: 'Optional strftime pattern, e.g. "%H:%M %Z" (default: "%b %-d, %Y, %-I:%M %p", as in "Nov 10, 2026, 9:00 AM")',
    maxLength: 100,
};

// A date-time without an offset would be ambiguous.
for (const tool of tools) {
    const date = tool.parameters.properties.date;
    if (date) date.description = 'Optional ISO 8601 date-time with "Z" or a UTC offset, e.g. "2026-07-01T09:00:00-04:00" (default: now)';
}

writeFileSync(new URL('../data/tools.json', import.meta.url), JSON.stringify(tools, null, 2) + '\n');
console.log(`${tools.length} tools`);
