set(also)
if(CONFIG_PRETEND)
  set(also "pretend.c")
else()
  set(also "air.c")
endif()
idf_component_register(SRCS "main.c" "net.c" "crypt.c" "enter.S" ${also}
  PRIV_REQUIRES esp_wifi esp_netif esp_event esp_eth esp_hw_support esp_mm hal lwip mbedtls spi_flash esp_system soc)
target_compile_options(${COMPONENT_LIB} PRIVATE -Wall -Wextra -Werror)
