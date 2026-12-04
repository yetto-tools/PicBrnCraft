#include <initguid.h>
#include "Pl2303Com.h"

static const ULONG Pl2303DefaultBaudRate = 19200;
static const UCHAR Pl2303DefaultDataBits = 8;
static const UCHAR Pl2303DefaultStopBits = STOP_BIT_1;
static const UCHAR Pl2303DefaultParity = NO_PARITY;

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
        WDFUSBPIPE pipe;
        WDF_USB_PIPE_INFORMATION_INIT(&pipeInfo);
        pipe = WdfUsbInterfaceGetConfiguredPipe(usbInterface, index, &pipeInfo);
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

static NTSTATUS
Pl2303ControlTransfer(
    _In_ WDFUSBDEVICE UsbDevice,
    _In_ WDF_USB_CONTROL_SETUP_PACKET* Setup,
    _In_opt_ PVOID Buffer,
    _In_ size_t BufferLength
    )
{
    WDF_MEMORY_DESCRIPTOR descriptor;
    if (BufferLength == 0) {
        WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&descriptor, NULL, 0);
    } else {
        WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&descriptor, Buffer, (ULONG)BufferLength);
    }
    return WdfUsbTargetDeviceSendControlTransferSynchronously(
        UsbDevice,
        WDF_NO_HANDLE,
        NULL,
        Setup,
        &descriptor,
        NULL
    );
}

static NTSTATUS
Pl2303VendorWrite(
    _In_ WDFUSBDEVICE UsbDevice,
    _In_ USHORT Value,
    _In_ USHORT Index
    )
{
    WDF_USB_CONTROL_SETUP_PACKET setup;
    WDF_USB_CONTROL_SETUP_PACKET_INIT_VENDOR(
        &setup,
        BmRequestHostToDevice,
        BmRequestToDevice,
        0x01,
        Value,
        Index
    );
    return Pl2303ControlTransfer(UsbDevice, &setup, NULL, 0);
}

static NTSTATUS
Pl2303VendorRead(
    _In_ WDFUSBDEVICE UsbDevice,
    _In_ USHORT Value,
    _Out_ UCHAR* Data
    )
{
    WDF_USB_CONTROL_SETUP_PACKET setup;
    WDF_USB_CONTROL_SETUP_PACKET_INIT_VENDOR(
        &setup,
        BmRequestDeviceToHost,
        BmRequestToDevice,
        0x01,
        Value,
        0
    );
    return Pl2303ControlTransfer(UsbDevice, &setup, Data, sizeof(*Data));
}

static NTSTATUS
Pl2303WriteRegister(
    _In_ WDFUSBDEVICE UsbDevice,
    _In_ USHORT Register,
    _In_ UCHAR Data
    )
{
    return Pl2303VendorWrite(UsbDevice, Register, Data);
}

static NTSTATUS
Pl2303ReadRegister(
    _In_ WDFUSBDEVICE UsbDevice,
    _In_ USHORT Register,
    _Out_ UCHAR* Data
    )
{
    return Pl2303VendorRead(UsbDevice, (USHORT)(Register | 0x80), Data);
}

static NTSTATUS
Pl2303ReadEeprom(
    _In_ WDFUSBDEVICE UsbDevice,
    _In_ USHORT Address,
    _Out_ UCHAR* Data
    )
{
    UCHAR ignored;
    NTSTATUS status = Pl2303VendorWrite(UsbDevice, 0x0404, Address);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    LARGE_INTEGER delay;
    delay.QuadPart = -50 * 10 * 1000;
    KeDelayExecutionThread(KernelMode, FALSE, &delay);
    status = Pl2303VendorRead(UsbDevice, 0x8484, &ignored);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    return Pl2303VendorRead(UsbDevice, 0x8383, Data);
}

static NTSTATUS
Pl2303SetLineCoding(
    _In_ PPL2303_CONTEXT Context,
    _In_ ULONG BaudRate,
    _In_ UCHAR StopBits,
    _In_ UCHAR Parity,
    _In_ UCHAR DataBits
    )
{
    UCHAR lineCoding[7];
    WDF_USB_CONTROL_SETUP_PACKET setup;

    RtlZeroMemory(lineCoding, sizeof(lineCoding));
    RtlCopyMemory(lineCoding, &BaudRate, sizeof(BaudRate));
    lineCoding[4] = StopBits;
    lineCoding[5] = Parity;
    lineCoding[6] = DataBits;

    WDF_USB_CONTROL_SETUP_PACKET_INIT_CLASS(
        &setup,
        BmRequestHostToDevice,
        BmRequestToInterface,
        0x20,
        0,
        0
    );
    return Pl2303ControlTransfer(Context->UsbDevice, &setup, lineCoding, sizeof(lineCoding));
}

static NTSTATUS
Pl2303SetLines(
    _In_ PPL2303_CONTEXT Context,
    _In_ BOOLEAN Dtr,
    _In_ BOOLEAN Rts
    )
{
    WDF_USB_CONTROL_SETUP_PACKET setup;
    USHORT value = (USHORT)(Dtr ? 1 : 0) | (USHORT)(Rts ? 2 : 0);

    WDF_USB_CONTROL_SETUP_PACKET_INIT_CLASS(
        &setup,
        BmRequestHostToDevice,
        BmRequestToInterface,
        0x22,
        value,
        0
    );
    NTSTATUS status = Pl2303ControlTransfer(Context->UsbDevice, &setup, NULL, 0);
    if (NT_SUCCESS(status)) {
        Context->Dtr = Dtr;
        Context->Rts = Rts;
    }
    return status;
}

static NTSTATUS
Pl2303InitializeDevice(
    _In_ PPL2303_CONTEXT Context
    )
{
    UCHAR signature[2];
    UCHAR ignored;
    NTSTATUS status = Pl2303ReadEeprom(Context->UsbDevice, 0, &signature[0]);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    status = Pl2303ReadEeprom(Context->UsbDevice, 1, &signature[1]);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    if (signature[0] != 0x7B || signature[1] != 0x06) {
        status = Pl2303WriteRegister(Context->UsbDevice, 0, 0x01);
        if (!NT_SUCCESS(status)) {
            return status;
        }
        status = Pl2303WriteRegister(Context->UsbDevice, 1, 0x00);
        if (!NT_SUCCESS(status)) {
            return status;
        }
        status = Pl2303WriteRegister(Context->UsbDevice, 2, 0x44);
        if (!NT_SUCCESS(status)) {
            return status;
        }
    }
    for (USHORT registerIndex = 0; registerIndex < 3; ++registerIndex) {
        status = Pl2303ReadRegister(Context->UsbDevice, registerIndex, &ignored);
        if (!NT_SUCCESS(status)) {
            return status;
        }
    }

    WDF_USB_CONTROL_SETUP_PACKET clearFeature;
    WDF_USB_CONTROL_SETUP_PACKET_INIT(
        &clearFeature,
        BmRequestHostToDevice,
        BmRequestToDevice,
        USB_REQUEST_CLEAR_FEATURE,
        1,
        0
    );
    status = Pl2303ControlTransfer(Context->UsbDevice, &clearFeature, NULL, 0);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    status = Pl2303SetLineCoding(
        Context,
        Pl2303DefaultBaudRate,
        Pl2303DefaultStopBits,
        Pl2303DefaultParity,
        Pl2303DefaultDataBits
    );
    if (!NT_SUCCESS(status)) {
        return status;
    }
    status = Pl2303VendorWrite(Context->UsbDevice, 0x0B0B, 2);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    status = Pl2303VendorWrite(Context->UsbDevice, 0x0909, 0);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    status = Pl2303VendorWrite(Context->UsbDevice, 0x0808, 0);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    return Pl2303SetLines(Context, FALSE, FALSE);
}

static NTSTATUS
Pl2303ForwardPipeRequest(
    _In_ WDFREQUEST Request,
    _In_ WDFUSBPIPE Pipe,
    _In_ BOOLEAN Read
    )
{
    WDFMEMORY memory;
    NTSTATUS status = Read
        ? WdfRequestRetrieveOutputMemory(Request, &memory)
        : WdfRequestRetrieveInputMemory(Request, &memory);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    status = Read
        ? WdfUsbTargetPipeFormatRequestForRead(Pipe, Request, memory, NULL)
        : WdfUsbTargetPipeFormatRequestForWrite(Pipe, Request, memory, NULL);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    WdfRequestSetCompletionRoutine(Request, Pl2303EvtUsbRequestComplete, NULL);
    if (!WdfRequestSend(Request, WdfUsbTargetPipeGetIoTarget(Pipe), NULL)) {
        return WdfRequestGetStatus(Request);
    }
    return STATUS_PENDING;
}

VOID
Pl2303EvtUsbRequestComplete(
    _In_ WDFREQUEST Request,
    _In_ WDFIOTARGET Target,
    _In_ PWDF_REQUEST_COMPLETION_PARAMS Params,
    _In_ WDFCONTEXT Context
    )
{
    UNREFERENCED_PARAMETER(Target);
    UNREFERENCED_PARAMETER(Context);
    WdfRequestCompleteWithInformation(Request, Params->IoStatus.Status, Params->IoStatus.Information);
}

VOID
Pl2303EvtIoRead(
    _In_ WDFQUEUE Queue,
    _In_ WDFREQUEST Request,
    _In_ size_t Length
    )
{
    UNREFERENCED_PARAMETER(Length);
    WDFDEVICE device = WdfIoQueueGetDevice(Queue);
    PPL2303_CONTEXT context = Pl2303GetContext(device);
    NTSTATUS status = context->BulkIn == NULL ? STATUS_DEVICE_NOT_READY : Pl2303ForwardPipeRequest(Request, context->BulkIn, TRUE);
    if (status != STATUS_PENDING) {
        WdfRequestComplete(Request, status);
    }
}

VOID
Pl2303EvtIoWrite(
    _In_ WDFQUEUE Queue,
    _In_ WDFREQUEST Request,
    _In_ size_t Length
    )
{
    UNREFERENCED_PARAMETER(Length);
    WDFDEVICE device = WdfIoQueueGetDevice(Queue);
    PPL2303_CONTEXT context = Pl2303GetContext(device);
    NTSTATUS status = context->BulkOut == NULL ? STATUS_DEVICE_NOT_READY : Pl2303ForwardPipeRequest(Request, context->BulkOut, FALSE);
    if (status != STATUS_PENDING) {
        WdfRequestComplete(Request, status);
    }
}

static NTSTATUS
Pl2303CompleteBuffer(
    _In_ WDFREQUEST Request,
    _In_ PVOID Buffer,
    _In_ size_t BufferSize
    )
{
    PVOID output;
    NTSTATUS status = WdfRequestRetrieveOutputBuffer(Request, BufferSize, &output, NULL);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    RtlCopyMemory(output, Buffer, BufferSize);
    WdfRequestCompleteWithInformation(Request, STATUS_SUCCESS, BufferSize);
    return STATUS_SUCCESS;
}

VOID
Pl2303EvtIoDeviceControl(
    _In_ WDFQUEUE Queue,
    _In_ WDFREQUEST Request,
    _In_ size_t OutputBufferLength,
    _In_ size_t InputBufferLength,
    _In_ ULONG IoControlCode
    )
{
    UNREFERENCED_PARAMETER(OutputBufferLength);
    UNREFERENCED_PARAMETER(InputBufferLength);
    WDFDEVICE device = WdfIoQueueGetDevice(Queue);
    PPL2303_CONTEXT context = Pl2303GetContext(device);
    NTSTATUS status = STATUS_SUCCESS;
    BOOLEAN CompletedByHelper = FALSE;

    switch (IoControlCode) {
    case IOCTL_SERIAL_SET_BAUD_RATE: {
        PSERIAL_BAUD_RATE baud;
        status = WdfRequestRetrieveInputBuffer(Request, sizeof(*baud), (PVOID*)&baud, NULL);
        if (NT_SUCCESS(status)) {
            status = Pl2303SetLineCoding(context, baud->BaudRate, context->LineControl.StopBits, context->LineControl.Parity, context->LineControl.WordLength);
            if (NT_SUCCESS(status)) {
                context->BaudRate = baud->BaudRate;
            }
        }
        break;
    }
    case IOCTL_SERIAL_GET_BAUD_RATE:
        status = Pl2303CompleteBuffer(Request, &context->BaudRate, sizeof(context->BaudRate));
        CompletedByHelper = NT_SUCCESS(status);
        break;
    case IOCTL_SERIAL_SET_LINE_CONTROL: {
        PSERIAL_LINE_CONTROL line;
        status = WdfRequestRetrieveInputBuffer(Request, sizeof(*line), (PVOID*)&line, NULL);
        if (NT_SUCCESS(status)) {
            status = Pl2303SetLineCoding(context, context->BaudRate, line->StopBits, line->Parity, line->WordLength);
            if (NT_SUCCESS(status)) {
                context->LineControl = *line;
            }
        }
        break;
    }
    case IOCTL_SERIAL_GET_LINE_CONTROL:
        status = Pl2303CompleteBuffer(Request, &context->LineControl, sizeof(context->LineControl));
        CompletedByHelper = NT_SUCCESS(status);
        break;
    case IOCTL_SERIAL_SET_DTR:
        status = Pl2303SetLines(context, TRUE, context->Rts);
        break;
    case IOCTL_SERIAL_CLR_DTR:
        status = Pl2303SetLines(context, FALSE, context->Rts);
        break;
    case IOCTL_SERIAL_SET_RTS:
        status = Pl2303SetLines(context, context->Dtr, TRUE);
        break;
    case IOCTL_SERIAL_CLR_RTS:
        status = Pl2303SetLines(context, context->Dtr, FALSE);
        break;
    case IOCTL_SERIAL_GET_MODEMSTATUS: {
        ULONG modemStatus = 0;
        status = Pl2303CompleteBuffer(Request, &modemStatus, sizeof(modemStatus));
        CompletedByHelper = NT_SUCCESS(status);
        break;
    }
    case IOCTL_SERIAL_SET_TIMEOUTS: {
        PSERIAL_TIMEOUTS timeouts;
        status = WdfRequestRetrieveInputBuffer(Request, sizeof(*timeouts), (PVOID*)&timeouts, NULL);
        if (NT_SUCCESS(status)) {
            context->Timeouts = *timeouts;
        }
        break;
    }
    case IOCTL_SERIAL_GET_TIMEOUTS:
        status = Pl2303CompleteBuffer(Request, &context->Timeouts, sizeof(context->Timeouts));
        CompletedByHelper = NT_SUCCESS(status);
        break;
    case IOCTL_SERIAL_SET_CHARS:
    case IOCTL_SERIAL_SET_HANDFLOW:
    case IOCTL_SERIAL_SET_WAIT_MASK:
    case IOCTL_SERIAL_PURGE:
        status = STATUS_SUCCESS;
        break;
    case IOCTL_SERIAL_GET_PROPERTIES: {
        SERIAL_COMMPROP properties;
        RtlZeroMemory(&properties, sizeof(properties));
        properties.PacketLength = sizeof(properties);
        properties.PacketVersion = 2;
        properties.ServiceMask = SERIAL_SP_SERIALCOMM;
        properties.MaxTxQueue = 64 * 1024;
        properties.MaxRxQueue = 64 * 1024;
        properties.MaxBaud = SERIAL_BAUD_USER;
        properties.SettableBaud = SERIAL_BAUD_075 | SERIAL_BAUD_110 | SERIAL_BAUD_300 | SERIAL_BAUD_1200 | SERIAL_BAUD_2400 | SERIAL_BAUD_4800 | SERIAL_BAUD_9600 | SERIAL_BAUD_19200 | SERIAL_BAUD_38400 | SERIAL_BAUD_57600 | SERIAL_BAUD_115200;
        properties.SettableParams = SERIAL_SP_BAUD | SERIAL_SP_DATABITS | SERIAL_SP_PARITY | SERIAL_SP_STOPBITS;
        properties.SettableData = SERIAL_DATABITS_5 | SERIAL_DATABITS_6 | SERIAL_DATABITS_7 | SERIAL_DATABITS_8;
        properties.SettableStopParity = SERIAL_STOPBITS_10 | SERIAL_STOPBITS_15 | SERIAL_STOPBITS_20 | SERIAL_PARITY_NONE | SERIAL_PARITY_ODD | SERIAL_PARITY_EVEN;
        status = Pl2303CompleteBuffer(Request, &properties, sizeof(properties));
        CompletedByHelper = NT_SUCCESS(status);
        break;
    }
    default:
        status = STATUS_NOT_SUPPORTED;
        break;
    }

    if (!CompletedByHelper) {
        WdfRequestComplete(Request, status);
    }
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
    status = Pl2303SelectPipes(context->UsbDevice, &context->BulkIn, &context->BulkOut);
    if (!NT_SUCCESS(status)) {
        return status;
    }
    return Pl2303InitializeDevice(context);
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

    status = WdfDeviceCreateDeviceInterface(device, &GUID_DEVINTERFACE_COMPORT, NULL);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    DECLARE_CONST_UNICODE_STRING(comLink, PL2303_COM_NAME);
    status = WdfDeviceCreateSymbolicLink(device, &comLink);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    WDF_IO_QUEUE_CONFIG queueConfig;
    WDF_IO_QUEUE_CONFIG_INIT_DEFAULT_QUEUE(&queueConfig, WdfIoQueueDispatchSequential);
    queueConfig.EvtIoRead = Pl2303EvtIoRead;
    queueConfig.EvtIoWrite = Pl2303EvtIoWrite;
    queueConfig.EvtIoDeviceControl = Pl2303EvtIoDeviceControl;
    status = WdfIoQueueCreate(device, &queueConfig, WDF_NO_OBJECT_ATTRIBUTES, WDF_NO_HANDLE);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    PPL2303_CONTEXT context = Pl2303GetContext(device);
    context->BaudRate = Pl2303DefaultBaudRate;
    context->LineControl.StopBits = Pl2303DefaultStopBits;
    context->LineControl.Parity = Pl2303DefaultParity;
    context->LineControl.WordLength = Pl2303DefaultDataBits;
    context->Timeouts.ReadIntervalTimeout = MAXULONG;
    context->Timeouts.ReadTotalTimeoutMultiplier = 0;
    context->Timeouts.ReadTotalTimeoutConstant = 0;
    context->Timeouts.WriteTotalTimeoutMultiplier = 0;
    context->Timeouts.WriteTotalTimeoutConstant = 0;
    return STATUS_SUCCESS;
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

