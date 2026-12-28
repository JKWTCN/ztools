import { ref, watch } from "vue";
import { english } from "./en";
import { nativeEnglish } from "./native-en";

type Language = "zh-CN" | "en";

export const language = ref<Language>(localStorage.getItem("ztools.language") === "en" ? "en" : "zh-CN");

watch(language, (value) => {
  document.documentElement.lang = value;
  localStorage.setItem("ztools.language", value);
}, { immediate: true });

export function t(message: string, values?: readonly unknown[]): string {
  const text = language.value === "en" && Object.prototype.hasOwnProperty.call(english, message)
    ? english[message]
    : message;
  return values ? text.replace(/\{(\d+)\}/g, (_, index: string) => String(values[Number(index)])) : text;
}

const nativePatterns = Object.entries(nativeEnglish)
  .filter(([message]) => message.includes("{0}"))
  .map(([message, english]) => ({
    pattern: new RegExp("^" + message.split(/\{\d+\}/).map((part) =>
      part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("([\\s\\S]+?)") + "$"),
    english,
  }));

export function nativeMessage(message: string): string {
  if (language.value !== "en" || !/\p{Script=Han}/u.test(message)) return message;
  if (Object.prototype.hasOwnProperty.call(nativeEnglish, message)) return nativeEnglish[message];
  const translated = t(message);
  if (translated !== message) return translated;
  for (const entry of nativePatterns) {
    const match = entry.pattern.exec(message);
    if (match) return entry.english.replace(/\{(\d+)\}/g, (_, index: string) => nativeMessage(match[Number(index) + 1]));
  }
  return message;
}
