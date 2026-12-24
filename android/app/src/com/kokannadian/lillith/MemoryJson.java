package com.kokannadian.lillith;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Tiny strict JSON reader for the memory engine's replies (pure Java, so the host JVM tests can
 * use it; org.json is a stub there). Values: Map, List, String, Long, Double, Boolean, null.
 * Malformed input parses to null; callers treat that as "memory unavailable".
 */
final class MemoryJson {
    private MemoryJson() {}

    static Object parse(String s) {
        if (s == null) return null;
        P p = new P(s);
        try {
            p.ws();
            Object v = p.value(0);
            p.ws();
            return p.i == s.length() ? v : null;
        } catch (RuntimeException e) {
            return null;
        }
    }

    @SuppressWarnings("unchecked")
    static Map<String, Object> object(Object v) {
        return v instanceof Map ? (Map<String, Object>) v : null;
    }

    @SuppressWarnings("unchecked")
    static List<Object> array(Object v) {
        return v instanceof List ? (List<Object>) v : null;
    }

    static String str(Map<String, Object> m, String k) {
        Object v = m == null ? null : m.get(k);
        return v instanceof String ? (String) v : null;
    }

    static boolean bool(Map<String, Object> m, String k) {
        Object v = m == null ? null : m.get(k);
        return v instanceof Boolean && (Boolean) v;
    }

    static long num(Map<String, Object> m, String k, long dflt) {
        Object v = m == null ? null : m.get(k);
        if (v instanceof Long) return (Long) v;
        if (v instanceof Double) return (long) (double) (Double) v;
        return dflt;
    }

    static double dbl(Map<String, Object> m, String k, double dflt) {
        Object v = m == null ? null : m.get(k);
        if (v instanceof Long) return (double) (Long) v;
        if (v instanceof Double) return (Double) v;
        return dflt;
    }

    private static final class P {
        final String s;
        int i;

        P(String s) {
            this.s = s;
        }

        void ws() {
            while (i < s.length()) {
                char c = s.charAt(i);
                if (c == ' ' || c == '\n' || c == '\r' || c == '\t') i++;
                else break;
            }
        }

        char next() {
            if (i >= s.length()) throw new IllegalStateException("eof");
            return s.charAt(i++);
        }

        void expect(char c) {
            if (next() != c) throw new IllegalStateException("expected " + c);
        }

        void lit(String w) {
            if (!s.startsWith(w, i)) throw new IllegalStateException("literal");
            i += w.length();
        }

        Object value(int depth) {
            if (depth > 32) throw new IllegalStateException("too deep");
            char c = next();
            switch (c) {
                case '{': {
                    Map<String, Object> m = new HashMap<>();
                    ws();
                    if (i < s.length() && s.charAt(i) == '}') { i++; return m; }
                    while (true) {
                        ws();
                        String k = string();
                        ws();
                        expect(':');
                        ws();
                        m.put(k, value(depth + 1));
                        ws();
                        char e = next();
                        if (e == '}') return m;
                        if (e != ',') throw new IllegalStateException("object");
                    }
                }
                case '[': {
                    List<Object> l = new ArrayList<>();
                    ws();
                    if (i < s.length() && s.charAt(i) == ']') { i++; return l; }
                    while (true) {
                        ws();
                        l.add(value(depth + 1));
                        ws();
                        char e = next();
                        if (e == ']') return l;
                        if (e != ',') throw new IllegalStateException("array");
                    }
                }
                case '"':
                    i--;
                    return string();
                case 't': i--; lit("true"); return Boolean.TRUE;
                case 'f': i--; lit("false"); return Boolean.FALSE;
                case 'n': i--; lit("null"); return null;
                default:
                    i--;
                    return number();
            }
        }

        String string() {
            expect('"');
            StringBuilder sb = new StringBuilder();
            while (true) {
                char c = next();
                if (c == '"') return sb.toString();
                if (c < 0x20) throw new IllegalStateException("control char");
                if (c != '\\') { sb.append(c); continue; }
                char e = next();
                switch (e) {
                    case '"': sb.append('"'); break;
                    case '\\': sb.append('\\'); break;
                    case '/': sb.append('/'); break;
                    case 'b': sb.append('\b'); break;
                    case 'f': sb.append('\f'); break;
                    case 'n': sb.append('\n'); break;
                    case 'r': sb.append('\r'); break;
                    case 't': sb.append('\t'); break;
                    case 'u':
                        if (i + 4 > s.length()) throw new IllegalStateException("\\u");
                        sb.append((char) Integer.parseInt(s.substring(i, i + 4), 16));
                        i += 4;
                        break;
                    default: throw new IllegalStateException("escape");
                }
            }
        }

        Object number() {
            int st = i;
            if (i < s.length() && s.charAt(i) == '-') i++;
            boolean real = false;
            while (i < s.length()) {
                char c = s.charAt(i);
                if (c >= '0' && c <= '9') i++;
                else if (c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-') { real = true; i++; }
                else break;
            }
            String t = s.substring(st, i);
            if (t.isEmpty() || t.equals("-")) throw new IllegalStateException("number");
            return real ? (Object) Double.parseDouble(t) : (Object) Long.parseLong(t);
        }
    }
}
