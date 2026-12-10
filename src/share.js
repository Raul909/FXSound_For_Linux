/** Share links into the website's EQ Lab (landing/eq/). */

const EQ_LAB = "https://fxsound-linux.pages.dev/eq/";
const FX_KEYS = ["fidelity", "ambiance", "dynamic", "surround", "bass"];

/**
 * A link to the website's EQ Lab that opens with this sound loaded, so it can
 * be heard in a browser and saved into another FXSound. Same parameters as
 * landing/eq/ reads: n (name), eq (ten gains), fx (five effect amounts).
 */
export function shareLink(name, eq, fx) {
    const num = (v) => String(Math.round((Number(v) || 0) * 10) / 10);
    const params = new URLSearchParams({
        n: name,
        eq: eq.map(num).join(","),
        fx: FX_KEYS.map((k) => num(fx[k])).join(","),
    });
    // Commas read better than %2C and parse the same.
    return `${EQ_LAB}#${params.toString().replace(/%2C/g, ",")}`;
}
