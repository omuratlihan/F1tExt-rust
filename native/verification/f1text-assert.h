#pragma once

// The default UCRT assert records the build machine's full source paths
// for headers in the Cargo registry. Keep expression, line and the native
// assertion handler, with a fixed public component name in place of the path.
#if defined(_MSC_VER) && defined(__cplusplus) && !defined(IM_ASSERT)
#include <assert.h>
#define IM_ASSERT(expr) \
    static_cast<void>(!!(expr) || (_wassert(_CRT_WIDE(#expr), L"Dear ImGui", __LINE__), 0))
#endif
