#pragma once
#include <stddef.h>
/* Swaps Phoenix's texts for the ones in `file`. Answers what went wrong, or 0 and how many it swapped */
const char *jisr_language(const wchar_t *file, size_t *texts);
