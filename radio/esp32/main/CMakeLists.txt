set(also)
if(CONFIG_PRETEND)
  set(also "pretend.c")
else()
  set(also "air.c")
endif()
# Only programs with "dock camera" get the part for that, because it takes room.
set(eye)
if("$ENV{EYE}" STREQUAL "pretend")
  list(APPEND also "eye_pretend.c" "eye_auto.c")
elseif("$ENV{EYE}" STREQUAL "real")
  list(APPEND also "eye.c" "eye_auto.c" "eye_small.c")
  set(eye esp32-camera)
endif()
idf_component_register(SRCS "main.c" "net.c" "renew.c" "crypt.c" "last.c" "enter.S" ${also}
  PRIV_INCLUDE_DIRS $ENV{PICTURES}
  LDFRAGMENTS linker.lf
  PRIV_REQUIRES ${eye} app_update esp_timer esp_wifi esp_netif esp_event esp_eth esp_hw_support esp_mm hal lwip mbedtls spi_flash esp_system esp_psram soc)
# See last.c.
target_link_libraries(${COMPONENT_LIB} INTERFACE "-Wl,--wrap=esp_panic_handler")
target_compile_options(${COMPONENT_LIB} PRIVATE -Wall -Wextra -Werror)
if(NOT "$ENV{EYE}" STREQUAL "")
  target_compile_definitions(${COMPONENT_LIB} PRIVATE EYE)
endif()
if("$ENV{EYE}" STREQUAL "real")
  # See eye_small.c.
  target_link_libraries(${COMPONENT_LIB} INTERFACE "-Wl,--wrap=heap_caps_aligned_alloc" "-Wl,--wrap=ll_cam_memcpy"
    "-Wl,--wrap=SCCB_Write" "-Wl,--wrap=SCCB_Write16")
endif()
