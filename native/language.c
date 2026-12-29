/*
 * Puts another language into Discord Phoenix's interface. Phoenix carries a list of texts per
 * part and language ("locales/voice/de.slots"), one after another with a zero byte between.
 * This swaps the texts of "English, UK" in memory for the translations in a file, before
 * Phoenix reads them. A text without a translation stays English. If the lists are not where
 * and how they are expected, nothing is changed.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#define _GNU_SOURCE
#include <fcntl.h>
#include <link.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

struct span { const uint8_t *at; size_t len; };
struct program { struct span fixed, data; };
struct name { const char *text; size_t len; uint64_t id; };
struct entry { uint32_t start, end, size, packed; };
struct assets { const struct name *names; size_t name_count; struct entry *entries; size_t entry_count; size_t align, none; uint8_t *bytes; size_t len; };

static int find_program(struct dl_phdr_info *info, size_t size, void *out)
{
    (void)size;
    struct program *p = out;
    for (int i = 0; i < info->dlpi_phnum; i++) {
        const ElfW(Phdr) *h = &info->dlpi_phdr[i];
        if (h->p_type != PT_LOAD) continue;
        struct span *to = h->p_flags == PF_R ? &p->fixed : (h->p_flags & PF_W) ? &p->data : 0;
        if (to && h->p_filesz > to->len) *to = (struct span){(const uint8_t *)info->dlpi_addr + h->p_vaddr, h->p_filesz};
    }
    return 1; /* the program itself comes first */
}

static int within(struct span s, const void *at, size_t len)
{
    uintptr_t a = (uintptr_t)at, from = (uintptr_t)s.at;
    return a >= from && len <= s.len && a - from <= s.len - len;
}

static const struct assets *find_assets(struct program p)
{
    static const char probe[] = "locales/app/en-GB.slots";
    const char *text = memmem(p.fixed.at, p.fixed.len, probe, sizeof probe - 1);
    if (!text) return 0;
    const uint64_t *from = (const uint64_t *)(((uintptr_t)p.data.at + 7) & ~(uintptr_t)7), *end = (const uint64_t *)(p.data.at + p.data.len - sizeof(struct assets));
    const struct name *one = 0;
    for (const uint64_t *q = from; q < end && !one; q++)
        if (q[0] == (uintptr_t)text && q[1] == sizeof probe - 1) one = (const struct name *)q;
    if (!one) return 0;
    for (const uint64_t *q = from; q < end; q++) {
        const struct assets *a = (const struct assets *)q;
        if (a->names > one || !a->name_count || a->name_count > 100000 || one >= a->names + a->name_count) continue;
        if (((uintptr_t)one - (uintptr_t)a->names) % sizeof *one || !within(p.data, a->names, a->name_count * sizeof *one)) continue;
        if (a->entry_count > 100000 || !within(p.fixed, a->entries, a->entry_count * sizeof *a->entries)) continue;
        if (a->len && within(p.fixed, a->bytes, a->len)) return a;
    }
    return 0;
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

static int read_words(const char *file, struct words *w)
{
    int fd = open(file, O_RDONLY | O_CLOEXEC);
    struct stat st;
    if (fd < 0) return 0;
    if (fstat(fd, &st) || st.st_size < 4) { close(fd); return 0; }
    char *all = mmap(0, st.st_size, PROT_READ, MAP_PRIVATE, fd, 0);
    close(fd);
    if (all == MAP_FAILED || all[st.st_size - 1]) return 0;
    size_t zeros = 0, room = 1024;
    for (off_t i = 0; i < st.st_size; i++) zeros += !all[i];
    if (zeros % 2) return 0;
    while (room < zeros * 2) room *= 2;
    *w = (struct words){calloc(room, sizeof *w->slot), room - 1};
    if (!w->slot) return 0;
    for (const char *s = all, *end = all + st.st_size; s < end;) {
        size_t n = strlen(s), i = hash(s, n) & w->mask;
        while (w->slot[i]) i = (i + 1) & w->mask;
        w->slot[i] = s;
        s += n + 1;
        s += strlen(s) + 1;
    }
    return 1;
}

static int unlock(const void *at, size_t len, int how)
{
    uintptr_t page = (uintptr_t)sysconf(_SC_PAGESIZE), from = (uintptr_t)at & ~(page - 1);
    return mprotect((void *)from, ((uintptr_t)at + len - from + page - 1) & ~(page - 1), how);
}

const char *jisr_language(const char *file)
{
    struct program p = {0};
    struct words words;
    dl_iterate_phdr(find_program, &p);
    if (!p.fixed.len || !p.data.len) return "Discord has another shape now";
    const struct assets *a = find_assets(p);
    if (!a) return "the texts were not found";
    if (!read_words(file, &words)) return "the translation can't be read";
    if (unlock(a->entries, a->entry_count * sizeof *a->entries, PROT_READ | PROT_WRITE)) return "the system refused a change";

    static const char tail[] = "/en-GB.slots";
    size_t done = 0, parts = 0;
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
        if (s > end && found && !unlock(at, room, PROT_READ | PROT_WRITE)) {
            memcpy(at, to, len);
            unlock(at, room, PROT_READ);
            e[0].end = e[0].start + len;
            e[0].size = len;
            e[1] = e[2] = e[0];
            done += found;
            parts++;
        }
        free(to);
    }
    unlock(a->entries, a->entry_count * sizeof *a->entries, PROT_READ);
    free(words.slot);
    fprintf(stderr, "jisr language: %zu texts in %zu parts\n", done, parts);
    return done ? 0 : "no text matched";
}
