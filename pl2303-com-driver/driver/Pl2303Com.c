#include "Pl2303Com.h"

static NTSTATUS
Pl2303SelectPipes(
    _In_ WDFUSBDEVICE UsbDevice,
    _Out_ WDFUSBPIPE* BulkIn,
    _Out_ WDFUSBPIPE* BulkOut
    )
{
    WDF_USB_DEVICE_SELECT_CONFIG_PARAMS config;
    WDFUSBINTERFACE usbInterface;
    WDF_USB_PIPE_INFORMATION pipeInfo;
    UCHAR index;

    *BulkIn = NULL;
    *BulkOut = NULL;
    WDF_USB_DEVICE_SELECT_CONFIG_PARAMS_INIT_SINGLE_INTERFACE(&config);

    NTSTATUS status = WdfUsbTargetDeviceSelectConfig(
        UsbDevice,
        WDF_NO_OBJECT_ATTRIBUTES,
        &config
    );
    if (!NT_SUCCESS(status)) {
        return status;
    }

    usbInterface = config.Types.SingleInterface.ConfiguredUsbInterface;
    if (usbInterface == NULL) {
        return STATUS_DEVICE_CONFIGURATION_ERROR;
    }

    for (index = 0; index < WdfUsbInterfaceGetNumConfiguredPipes(usbInterface); ++index) {
        WDF_USB_PIPE_INFORMATION_INIT(&pipeInfo);
        WDFUSBPIPE pipe = WdfUsbInterfaceGetConfiguredPipe(usbInterface, index, &pipeInfo);
        if (pipeInfo.PipeType != WdfUsbPipeTypeBulk) {
            continue;
        }
        if (WdfUsbTargetPipeIsInEndpoint(pipe) && *BulkIn == NULL) {
            *BulkIn = pipe;
        } else if (!WdfUsbTargetPipeIsInEndpoint(pipe) && *BulkOut == NULL) {
            *BulkOut = pipe;
        }
    }

    return (*BulkIn != NULL && *BulkOut != NULL) ? STATUS_SUCCESS : STATUS_DEVICE_CONFIGURATION_ERROR;
}

NTSTATUS
Pl2303EvtPrepareHardware(
    _In_ WDFDEVICE Device,
    _In_ WDFCMRESLIST ResourcesRaw,
    _In_ WDFCMRESLIST ResourcesTranslated
    )
{
    UNREFERENCED_PARAMETER(ResourcesRaw);
    UNREFERENCED_PARAMETER(ResourcesTranslated);

    PPL2303_CONTEXT context = Pl2303GetContext(Device);
    WDF_USB_DEVICE_CREATE_CONFIG createConfig;
    WDF_USB_DEVICE_CREATE_CONFIG_INIT(&createConfig, USBD_CLIENT_CONTRACT_VERSION_602);

    NTSTATUS status = WdfUsbTargetDeviceCreateWithParameters(
        Device,
        &createConfig,
        WDF_NO_OBJECT_ATTRIBUTES,
        &context->UsbDevice
    );
    if (!NT_SUCCESS(status)) {
        return status;
    }

    return Pl2303SelectPipes(context->UsbDevice, &context->BulkIn, &context->BulkOut);
}

NTSTATUS
Pl2303EvtReleaseHardware(
    _In_ WDFDEVICE Device,
    _In_ WDFCMRESLIST ResourcesTranslated
    )
{
    UNREFERENCED_PARAMETER(ResourcesTranslated);
    PPL2303_CONTEXT context = Pl2303GetContext(Device);
    context->BulkIn = NULL;
    context->BulkOut = NULL;
    context->UsbDevice = NULL;
    return STATUS_SUCCESS;
}

NTSTATUS
Pl2303EvtDeviceAdd(
    _In_ WDFDRIVER Driver,
    _Inout_ PWDFDEVICE_INIT DeviceInit
    )
{
    UNREFERENCED_PARAMETER(Driver);

    WdfDeviceInitSetDeviceType(DeviceInit, FILE_DEVICE_SERIAL_PORT);
    WdfDeviceInitSetExclusive(DeviceInit, TRUE);

    WDF_PNPPOWER_EVENT_CALLBACKS callbacks;
    WDF_PNPPOWER_EVENT_CALLBACKS_INIT(&callbacks);
    callbacks.EvtDevicePrepareHardware = Pl2303EvtPrepareHardware;
    callbacks.EvtDeviceReleaseHardware = Pl2303EvtReleaseHardware;
    WdfDeviceInitSetPnpPowerEventCallbacks(DeviceInit, &callbacks);

    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, PL2303_CONTEXT);
    WDFDEVICE device;
    NTSTATUS status = WdfDeviceCreate(&DeviceInit, &attributes, &device);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    WDF_IO_QUEUE_CONFIG queueConfig;
    WDF_IO_QUEUE_CONFIG_INIT_DEFAULT_QUEUE(&queueConfig, WdfIoQueueDispatchSequential);
    return WdfIoQueueCreate(device, &queueConfig, WDF_NO_OBJECT_ATTRIBUTES, WDF_NO_HANDLE);
}

NTSTATUS
DriverEntry(
    _In_ PDRIVER_OBJECT DriverObject,
    _In_ PUNICODE_STRING RegistryPath
    )
{
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, Pl2303EvtDeviceAdd);
    return WdfDriverCreate(
        DriverObject,
        RegistryPath,
        WDF_NO_OBJECT_ATTRIBUTES,
        &config,
        WDF_NO_HANDLE
    );
}
