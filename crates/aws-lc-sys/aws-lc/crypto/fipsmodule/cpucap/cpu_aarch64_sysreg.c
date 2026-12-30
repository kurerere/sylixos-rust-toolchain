// Copyright (c) 2023, Google Inc.
// SPDX-License-Identifier: ISC

#include "../../internal.h"

#if defined(OPENSSL_AARCH64) && !defined(OPENSSL_STATIC_ARMCAP) && \
    (defined(ANDROID_BAREMETAL) || defined(OPENSSL_SYLIXOS))

#include <openssl/arm_arch.h>

#define ID_AA64PFR0_EL1_ADVSIMD 5

#define ID_AA64ISAR0_EL1_AES 1
#define ID_AA64ISAR0_EL1_SHA1 2
#define ID_AA64ISAR0_EL1_SHA2 3
#define ID_AA64ISAR0_EL1_SHA3 8
#define ID_AA64ISAR0_EL1_RNDR 15

#define NBITS_ID_FIELD 4

#if defined(OPENSSL_SYLIXOS)
__attribute__((noinline))
static uint64_t read_id_aa64pfr0_el1(void) {
  register uint64_t r __asm__("x0");
  __asm__ volatile("mrs x0, id_aa64pfr0_el1" : "=r"(r));
  return r;
}

__attribute__((noinline))
static uint64_t read_id_aa64isar0_el1(void) {
  register uint64_t r __asm__("x0");
  __asm__ volatile("mrs x0, id_aa64isar0_el1" : "=r"(r));
  return r;
}
#else
#define READ_SYSREG(name)                \
  ({                                     \
    uint64_t _r;                         \
    __asm__("mrs %0, " name : "=r"(_r)); \
    _r;                                  \
  })
#endif

static unsigned get_id_field(uint64_t reg, unsigned field) {
  return (reg >> (field * NBITS_ID_FIELD)) & ((1 << NBITS_ID_FIELD) - 1);
}

static int get_signed_id_field(uint64_t reg, unsigned field) {
  unsigned value = get_id_field(reg, field);
  if (value & (1 << (NBITS_ID_FIELD - 1))) {
    return (int)(value | (UINT64_MAX << NBITS_ID_FIELD));
  } else {
    return (int)value;
  }
}

static uint32_t read_armcap(void) {
  uint32_t armcap = ARMV7_NEON;

#if defined(OPENSSL_SYLIXOS)
  uint64_t id_aa64pfr0_el1 = read_id_aa64pfr0_el1();
#else
  uint64_t id_aa64pfr0_el1 = READ_SYSREG("id_aa64pfr0_el1");
#endif

  if (get_signed_id_field(id_aa64pfr0_el1, ID_AA64PFR0_EL1_ADVSIMD) < 0) {
    // If AdvSIMD ("NEON") is missing, don't report other features either.
    // This matches OpenSSL.
    return 0;
  }

#if defined(OPENSSL_SYLIXOS)
  uint64_t id_aa64isar0_el1 = read_id_aa64isar0_el1();
#else
  uint64_t id_aa64isar0_el1 = READ_SYSREG("id_aa64isar0_el1");
#endif

  unsigned aes = get_id_field(id_aa64isar0_el1, ID_AA64ISAR0_EL1_AES);
  if (aes > 0) {
    armcap |= ARMV8_AES;
  }
  if (aes > 1) {
    armcap |= ARMV8_PMULL;
  }

  unsigned sha1 = get_id_field(id_aa64isar0_el1, ID_AA64ISAR0_EL1_SHA1);
  if (sha1 > 0) {
    armcap |= ARMV8_SHA1;
  }

  unsigned sha2 = get_id_field(id_aa64isar0_el1, ID_AA64ISAR0_EL1_SHA2);
  if (sha2 > 0) {
    armcap |= ARMV8_SHA256;
  }
  if (sha2 > 1) {
    armcap |= ARMV8_SHA512;
  }

#if defined(OPENSSL_SYLIXOS)
  unsigned sha3 = get_id_field(id_aa64isar0_el1, ID_AA64ISAR0_EL1_SHA3);
  if (sha3 > 0) {
    armcap |= ARMV8_SHA3;
  }

  unsigned rndr = get_id_field(id_aa64isar0_el1, ID_AA64ISAR0_EL1_RNDR);
  if (rndr > 0) {
    armcap |= ARMV8_RNG;
  }
#endif

  return armcap;
}

void OPENSSL_cpuid_setup(void) {
  OPENSSL_armcap_P |= read_armcap();
#if defined(OPENSSL_SYLIXOS)
  OPENSSL_cpucap_initialized = 1;
#endif
}

#endif  // OPENSSL_AARCH64 && !OPENSSL_STATIC_ARMCAP && (ANDROID_BAREMETAL || OPENSSL_SYLIXOS)
