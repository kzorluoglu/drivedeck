$(call inherit-product, $(SRC_TARGET_DIR)/product/sdk_phone_arm64.mk)

PRODUCT_NAME := drivedeck_android
PRODUCT_MODEL := DriveDeck Android
PRODUCT_PACKAGES += DriveDeckSystemUI DriveDeckAndroidSystemUIOverlay
PRODUCT_COPY_FILES += device/drivedeck/android/preferred-activities.xml:$(TARGET_COPY_OUT_PRODUCT)/etc/preferred-apps/drivedeck.xml
