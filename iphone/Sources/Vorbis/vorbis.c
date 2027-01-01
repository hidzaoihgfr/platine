// Le décodeur Ogg Vorbis de Sean Barrett (domaine public), tel que le distribue Ubuntu, sans ce qui ne sert pas ici.
#define STB_VORBIS_NO_PUSHDATA_API
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Weverything"
#include "stb_vorbis.h"
#pragma clang diagnostic pop
