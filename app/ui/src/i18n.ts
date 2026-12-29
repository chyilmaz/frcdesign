import tr from "./tr.json";

let turkish = navigator.language.startsWith("tr");

/** Empty means the language of the system */
export function setLanguage(language: string) {
  turkish = (language || navigator.language).startsWith("tr");
  document.documentElement.lang = turkish ? "tr" : "en";
}

export const isTurkish = () => turkish;

/** Texts that were shown without a translation; the tests look at it */
export const missing = new Set<string>();
Object.assign(window, { missing });

/** The English text is the key. `{0}` takes the first value. A text without a translation stays English. */
export function t(text: string, ...values: (string | number)[]): string {
  const translated = (tr as Record<string, string>)[text];
  if (turkish && text && !translated) missing.add(text);
  const found = (turkish && translated) || text;
  return values.reduce<string>((out, v, i) => out.replace(`{${i}}`, String(v)), found);
}

/** For texts of the core that can also be a unit or a number: without a word they stay as they are */
export const label = (text: string) => (/\p{L}{4}/u.test(text) || text in tr ? t(text) : text);

/** Errors of the core that have names or numbers in them */
const ERRORS: [RegExp, string][] = [
  [/^it must be from (\S+) to (\S+)( \S+|°)?$/, "$1 ile $2$3 arasında olmalı"],
  [/^a gear of pair (\d+) hits shaft (\d+)\. Use other teeth or a smaller bend\.$/, "$1. çiftin bir dişlisi $2. mile çarpıyor. Başka diş sayıları veya daha küçük bir büküm kullan."],
  [/^no (M4 )?screw of the library has a length from (\S+) to (\S+) mm$/, "kütüphanede $2 ile $3 mm arasında $1vida yok"],
  [/^the mounting holes of "(.+)" are not documented$/, "$1 için bağlantı delikleri belgelenmemiş"],
  [/^at most (\d+) characters$/, "en çok $1 karakter"],
  [/^the sketch cannot be solved: (.*)$/, "eskiz çözülemiyor: $1"],
  [/^(?:sketch: )?the sketch has no closed outline: (.*)$/, "eskizde kapalı çizgi yok: $1"],
  [/^(.+) must be from (\S+) to (\S+) mm, got (.+)$/, "$1 en az $2, en çok $3 mm olabilir; verilen $4"],
  [/^no screw of the library has the length for (.+) mm$/, "kütüphanede $1 mm kalınlığa uygun boyda cıvata yok"],
  [/^no screw of the library fits a hole of (.+) mm$/, "kütüphanede $1 mm deliğe uygun cıvata yok"],
  [/^(.+) is already joined to another instance$/, "$1 zaten başka bir ögeye bağlı"],
  [/^part (.+) has no active step$/, "$1 parçasında açık adım yok"],
  [/^part (.+): the first step must make a solid$/, "$1 parçası: ilk adım bir katı üretmeli"],
  [/^the motor (.+) has no complete data in the library$/, "$1 motorunun verisi kütüphanede eksik"],
  [/^(.+): the provider cannot be reached: .*$/, "$1: sağlayıcıya ulaşılamıyor"],
  [/^(.+) sent version (\d+) before you; get the changes first$/, "$1 senden önce $2. sürümü gönderdi; önce değişiklikleri al"],
  [/^"(.+)" is not joined to anything that leads to a held part$/, "$1, sabit bir parçaya giden hiçbir şeye bağlı değil"],
  [/^this project is on another server: (.+)$/, "bu proje başka bir sunucuda: $1"],
  [/^Google Drive refused \((\d+)\): (.*)$/, "Google Drive reddetti ($1): $2"],
  [/^Onshape could not translate it: (.*)$/, "Onshape dosyayı çeviremedi: $1"],
  [/^Onshape does not allow this: (.*)$/, "Onshape buna izin vermiyor: $1"],
  [/^Onshape refused \((\d+)\): (.*)$/, "Onshape reddetti ($1): $2"],
  [/^the API key is for (.+), and the link is for (.+)$/, "API anahtarı $1 için, bağlantı ise $2 için"],
  [/^(.*) \(the new document stays empty: (.+)\)$/, "$1 (yeni belge boş kaldı: $2)"],
  [/^the provider cannot be reached: .*$/, "sağlayıcıya ulaşılamıyor"],
  [/^this is not a project of FRC Tasarım: (.*)$/, "bu bir FRC Tasarım projesi değil: $1"],
  [/^this project of FRC Tasarım has the format (.+); only format 1 is known$/, "bu FRC Tasarım projesi $1 biçiminde; yalnız biçim 1 biliniyor"],
  [/^"(.+)" and "(.+)" move together; choose both or none$/, "$1 ve $2 birlikte hareket eder; ikisini de seç ya da hiçbirini"],
  [/^"(.+)" moves with "(.+)"; choose both or none$/, "$1, $2 ile hareket eder; ikisini de seç ya da hiçbirini"],
  [/^"(.+)" moves and "(.+)" does not; join them first$/, "$1 hareket eder, $2 etmez; önce onları bağla"],
  [/^the items are on "(.+)" and on "(.+)", which move differently$/, "ögeler $1 ve $2 üzerinde; bunlar farklı hareket eder"],
  [/^"(.+)" is locked$/, "$1 kilitli"],
  [/^the number must be from 2 to (\d+)$/, "sayı 2 ile $1 arasında olmalı"],
];

export const error = (text: string): string => {
  if (text.startsWith("invalid value: ") && !(text in tr)) return error(text.slice(15));
  // An error of the makers begins with the name of the field
  const [, field, rest] = (turkish && !(text in tr) && text.match(/^([^:]+): (.+)$/)) || [];
  if (field && field in tr && !ERRORS.some(([r]) => r.test(text))) return `${t(field)}: ${error(rest!)}`;
  const found = turkish && !(text in tr) && ERRORS.find(([r]) => r.test(text));
  if (found) return text.replace(...found);
  return turkish && !(text in tr) ? text : t(text);
};

export const number = (v: number, digits = 1) =>
  // Rounded first and "+ 0", so there is no "-0"
  (Math.round(v * 10 ** digits) / 10 ** digits + 0).toLocaleString(turkish ? "tr" : "en", { maximumFractionDigits: digits, minimumFractionDigits: 0 });
