/*
 * Puts another language into Discord Phoenix's interface. Phoenix carries a list of texts per
 * part and language ("locales/voice/de.slots"), one after another with a zero byte between.
 * This is the Windows counterpart of the Linux file of the same name. It swaps the texts of "English, UK" in memory for the translations in a file, before
 * Phoenix reads them. A text without a translation stays English. If the lists are not where
 * and how they are expected, nothing is changed.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include "language.h"

struct span { const uint8_t *at; size_t len; };
struct name { const char *text; size_t len; uint64_t id; };
struct entry { uint32_t start, end, size, packed; };
struct assets { const struct name *names; size_t name_count; struct entry *entries; size_t entry_count; size_t align, none; uint8_t *bytes; size_t len; };

/* The program's part that is only read. On Windows the lists and what points at them are all there */
static struct span find_fixed(void)
{
    const uint8_t *base = (const uint8_t *)GetModuleHandleW(0);
    const IMAGE_NT_HEADERS *nt = (const IMAGE_NT_HEADERS *)(base + ((const IMAGE_DOS_HEADER *)base)->e_lfanew);
    const IMAGE_SECTION_HEADER *part = IMAGE_FIRST_SECTION(nt);
    for (int i = 0; i < nt->FileHeader.NumberOfSections; i++, part++)
        if (!memcmp(part->Name, ".rdata", 7)) return (struct span){base + part->VirtualAddress, part->Misc.VirtualSize};
    return (struct span){0};
}

static int within(struct span s, const void *at, size_t len)
{
    uintptr_t a = (uintptr_t)at, from = (uintptr_t)s.at;
    return a >= from && len <= s.len && a - from <= s.len - len;
}

static const char *find_text(struct span s, const char *text, size_t len)
{
    for (const uint8_t *at = s.at, *end = s.at + s.len - len; at < end && (at = memchr(at, *text, end - at)); at++)
        if (!memcmp(at, text, len)) return (const char *)at;
    return 0;
}

static const struct assets *assets_from(struct span p, const void *start, const char *text, size_t len)
{
    const uint64_t *from = (const uint64_t *)(((uintptr_t)start + 7) & ~(uintptr_t)7), *end = (const uint64_t *)(p.at + p.len - sizeof(struct assets));
    const struct name *one = 0;
    for (const uint64_t *q = from; q < end && !one; q++)
        if (q[0] == (uintptr_t)text && q[1] == len) one = (const struct name *)q;
    if (!one) return 0;
    for (const uint64_t *q = from; q < end; q++) {
        const struct assets *a = (const struct assets *)q;
        if (a->names > one || !a->name_count || a->name_count > 100000 || one >= a->names + a->name_count) continue;
        if (((uintptr_t)one - (uintptr_t)a->names) % sizeof *one || !within(p, a->names, a->name_count * sizeof *one)) continue;
        if (a->entry_count > 100000 || !within(p, a->entries, a->entry_count * sizeof *a->entries)) continue;
        if (a->len && within(p, a->bytes, a->len)) return a;
    }
    return 0;
}

static const struct assets *find_assets(struct span p)
{
    static const char probe[] = "locales/app/en-GB.slots";
    const char *text = find_text(p, probe, sizeof probe - 1);
    if (!text) return 0;
    /* What points at the names comes right after them today, and reading the rest would slow the start */
    const struct assets *a = assets_from(p, text, text, sizeof probe - 1);
    return a ? a : assets_from(p, p.at, text, sizeof probe - 1);
}

/* ---- the translations: text, zero, translation, zero, ... ---- */

struct words { const char **slot; size_t mask; };

static uint64_t hash(const char *s, size_t n)
{
    uint64_t h = 14695981039346656037u;
    while (n--) h = (h ^ (uint8_t)*s++) * 1099511628211u;
    return h ^ h >> 29;
}

static const char *look_up(struct words w, const char *s, size_t n)
{
    for (size_t i = hash(s, n) & w.mask; w.slot[i]; i = (i + 1) & w.mask)
        if (!strncmp(w.slot[i], s, n) && !w.slot[i][n]) return w.slot[i] + n + 1;
    return 0;
}

static int read_words(const wchar_t *file, struct words *w)
{
    HANDLE from = CreateFileW(file, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (from == INVALID_HANDLE_VALUE) return 0;
    DWORD size = GetFileSize(from, 0), got = 0;
    char *all = size == INVALID_FILE_SIZE || size < 4 ? 0 : malloc(size); /* the words point into it */
    BOOL read = all && ReadFile(from, all, size, &got, 0) && got == size && !all[size - 1];
    CloseHandle(from);
    if (!read) return 0;
    size_t zeros = 0, room = 1024;
    for (DWORD i = 0; i < size; i++) zeros += !all[i];
    if (zeros % 2) return 0;
    while (room < zeros * 2) room *= 2;
    *w = (struct words){calloc(room, sizeof *w->slot), room - 1};
    if (!w->slot) return 0;
    for (const char *s = all, *end = all + size; s < end;) {
        size_t n = strlen(s), i = hash(s, n) & w->mask;
        while (w->slot[i]) i = (i + 1) & w->mask;
        w->slot[i] = s;
        s += n + 1;
        s += strlen(s) + 1;
    }
    return 1;
}

static int unlock(void *at, size_t len, DWORD how)
{
    DWORD old;
    return !VirtualProtect(at, len, how, &old);
}

const char *jisr_language(const wchar_t *file, size_t *texts)
{
    struct span p = find_fixed();
    struct words words;
    if (p.len < sizeof(struct assets)) return "Discord has another shape now";
    const struct assets *a = find_assets(p);
    if (!a) return "the texts were not found";
    if (!read_words(file, &words)) return "the translation can't be read";
    if (unlock(a->entries, a->entry_count * sizeof *a->entries, PAGE_READWRITE)) return "the system refused a change";

    static const char tail[] = "/en-GB.slots";
    size_t done = 0;
    for (size_t k = 0; k < a->name_count; k++) {
        const struct name *n = &a->names[k];
        if (n->len < 8 + sizeof tail || n->id + 2 >= a->entry_count || strncmp(n->text, "locales/", 8)) continue;
        if (memcmp(n->text + n->len - (sizeof tail - 1), tail, sizeof tail - 1)) continue;
        struct entry *e = &a->entries[n->id];
        /* Arabic takes more bytes than English, so the two lists behind this one (Spanish) make room */
        if (e[0].packed || e[1].packed || e[2].packed || e[0].end != e[1].start || e[1].end != e[2].start || e[2].end > a->len || e[0].start >= e[0].end || e[0].size != e[0].end - e[0].start) continue;
        size_t room = e[2].end - e[0].start, len = 0, found = 0;
        char *to = malloc(room);
        if (!to) break;
        const char *s = (const char *)a->bytes + e->start, *end = (const char *)a->bytes + e->end;
        while (s <= end) {
            const char *stop = memchr(s, 0, end - s);
            if (!stop) stop = end;
            const char *put = stop > s ? look_up(words, s, stop - s) : 0;
            size_t size = put ? strlen(put) : (size_t)(stop - s);
            if (len + size + 1 > room) break;
            memcpy(to + len, put ? put : s, size);
            len += size;
            found += !!put;
            if (stop == end) { s = end + 1; break; }
            to[len++] = 0;
            s = stop + 1;
        }
        uint8_t *at = a->bytes + e->start;
        if (s > end && found && !unlock(at, room, PAGE_READWRITE)) {
            memcpy(at, to, len);
            unlock(at, room, PAGE_READONLY);
            e[0].end = e[0].start + len;
            e[0].size = len;
            e[1] = e[2] = e[0];
            done += found;
        }
        free(to);
    }
    unlock(a->entries, a->entry_count * sizeof *a->entries, PAGE_READONLY);
    free(words.slot);
    *texts = done;
    return done ? 0 : "no text matched";
}
